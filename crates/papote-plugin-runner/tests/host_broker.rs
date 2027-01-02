//! The broker through the plugin host, as the server wires it: the host answers the runner's
//! `secret.read` from its secret source, `settings.get` with the plugin's settings, `slot.call`
//! through the core's rules and `claude.status` from its Claude source, hands each `activity` to the core's sink, and issues
//! the runner a proxy credential that its programs get in `HTTPS_PROXY` and that the core
//! proxy accepts for this plugin's allowlist only.

// Test helpers panic on a broken setup: that is a failing test, as an unwrap in a #[test] is.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use crate::host_lab;

use async_trait::async_trait;
use base64::Engine as _;
use host_lab::{Lab, built_runner, id, slow_timeouts, ws};
use papote_core::plugin::PluginHost;
use papote_core::plugin::activity::{Activity, ActivityInterface, ActivityOutcome};
use papote_core::plugin::anthropic_status::AnthropicStatus;
use papote_core::plugin::claude_status::{
    ClaudeCli, ClaudeStatus, ClaudeStatusSource, ClaudeStatusUnavailable,
};
use papote_core::plugin::names::PluginId;
use papote_core::plugin::provider_status::{
    ModelsFrom, ProviderKey, ProviderPluginStatus, ProviderStatusSource, ProviderStatusUnavailable,
};
use papote_core::plugin::secrets::SecretSource;
use papote_core::provider_list::{ApiKeyFound, KeyFound, ProviderState};
use papote_plugin_host::{ClaudeSource, ProviderSource, Sandbox, Secrets};
use papote_proxy::{Proxy, Report};
use serde_json::json;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};

struct OneSecret;

#[async_trait]
impl SecretSource for OneSecret {
    async fn read(
        &self,
        _workspace: &papote_core::ids::WorkspaceSlug,
        plugin: &PluginId,
        id: &str,
    ) -> Result<Option<String>, papote_core::plugin::secrets::SecretReadError> {
        if id == "locked" {
            return Err(papote_core::plugin::secrets::SecretReadError::Locked);
        }
        Ok((plugin.as_str() == "sandboxed" && id == "token").then(|| "s3cret".to_owned()))
    }
}

/// Says whether it was asked to refresh, in `problem`.
struct SaysRefresh;

#[async_trait]
impl ClaudeStatusSource for SaysRefresh {
    async fn status(&self, refresh: bool) -> Result<ClaudeStatus, ClaudeStatusUnavailable> {
        let mut cli = ClaudeCli::from_check(&Default::default(), None);
        cli.problem = Some(format!("refresh={refresh}"));
        Ok(ClaudeStatus::new(cli, None))
    }

    async fn anthropic_status(&self) -> Result<AnthropicStatus, ClaudeStatusUnavailable> {
        Ok(AnthropicStatus {
            api_key: ApiKeyFound::Stored,
        })
    }
}

/// Answers any provider asked, saying the id and whether it was asked to refresh in `detail`.
struct SaysProvider;

#[async_trait]
impl ProviderStatusSource for SaysProvider {
    async fn status(
        &self,
        provider: &str,
        refresh: bool,
    ) -> Result<ProviderPluginStatus, ProviderStatusUnavailable> {
        Ok(ProviderPluginStatus {
            provider: provider.to_owned(),
            label: provider.to_owned(),
            state: ProviderState::NotConfigured,
            detail: format!("refresh={refresh}"),
            problem: None,
            is_default: false,
            key: ProviderKey {
                found: KeyFound::None,
                variable: "X_API_KEY".into(),
                secret: "apiKey".into(),
            },
            models: Vec::new(),
            models_from: ModelsFrom::BuiltIn,
            list_failed: None,
            tiers: Vec::new(),
            detected_at: None,
        })
    }
}

/// A server on loopback that echoes what it reads, after `echo:`.
async fn echo_server() -> u16 {
    let listener = TcpListener::bind(("127.0.0.1", 0)).await.unwrap();
    let port = listener.local_addr().unwrap().port();
    tokio::spawn(async move {
        loop {
            let (mut s, _) = listener.accept().await.unwrap();
            tokio::spawn(async move {
                let mut buf = [0u8; 1024];
                let _ = s.write_all(b"echo:").await;
                while let Ok(n) = s.read(&mut buf).await {
                    if n == 0 || s.write_all(&buf[..n]).await.is_err() {
                        break;
                    }
                }
            });
        }
    });
    port
}

/// The platform shell's granted name, path and the arguments that print `HTTPS_PROXY`.
fn shell() -> (&'static str, PathBuf, Vec<&'static str>) {
    if cfg!(windows) {
        let root = std::env::var("SystemRoot").unwrap_or_else(|_| r"C:\Windows".into());
        let path = PathBuf::from(format!(r"{root}\System32\cmd.exe"));
        ("cmd", path, vec!["/D", "/C", "echo %HTTPS_PROXY%"])
    } else {
        (
            "sh",
            PathBuf::from("/bin/sh"),
            vec!["-c", "echo $HTTPS_PROXY"],
        )
    }
}

/// Polls `get` until it holds `n` items.
async fn at_least<T: Clone>(n: usize, get: impl Fn() -> Vec<T>) -> Vec<T> {
    for _ in 0..200 {
        let seen = get();
        if seen.len() >= n {
            return seen;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    get()
}

#[tokio::test]
async fn the_host_answers_secrets_records_activity_and_issues_the_proxy_credential() {
    let port = echo_server().await;
    let (name, path, args) = shell();
    let lab = Lab::with_permissions(json!({
        "network": [format!("http://localhost:{port}")],
        "programs": { "always": [name] },
        "secrets": [
            { "id": "token", "label": "Token", "description": "For the test" },
            { "id": "locked", "label": "Locked", "description": "Read while locked" },
        ],
    }));
    let proxied: Arc<Mutex<Vec<Activity>>> = Arc::default();
    let sink = proxied.clone();
    let report: Report = Arc::new(move |a| sink.lock().unwrap().push(a));
    let proxy = Proxy::start(report).await.unwrap();
    let sandbox = Sandbox {
        runner: built_runner(),
        app_data: lab.app_data(),
        home: None,
        proxy: Some(proxy.handle()),
        secrets: Secrets(Arc::new(OneSecret)),
        claude: ClaudeSource(Arc::new(SaysRefresh)),
        providers: ProviderSource(Arc::new(SaysProvider)),
        browser: Default::default(),
        terminal: Default::default(),
        run: Default::default(),
    };
    let (host, recorded) = lab.host_in(sandbox, slow_timeouts(), |g| {
        g.program_paths.insert(name.to_owned(), path.clone());
    });

    let secret = host
        .call_tool(&ws(), &id(), "secret", &json!({ "id": "token" }))
        .await
        .unwrap();
    assert!(secret.content == "s3cret", "the secret content differs");
    // `papote:plugin/settings`: relayed by the runner as `settings.get`, answered by the host.
    let settings = host
        .call_tool(&ws(), &id(), "settings", &json!({}))
        .await
        .unwrap();
    assert_eq!(settings.content, r#"{"level":3}"#, "{settings:?}");
    // `papote:plugin/claude`: relayed as `claude.status`, `refresh` checked by the core.
    let claude = |params| json!({ "params": params });
    let status = host
        .call_tool(&ws(), &id(), "claude", &claude(json!({ "refresh": true })))
        .await
        .unwrap();
    assert!(!status.is_error, "{status:?}");
    assert!(
        status.content.contains(r#""problem":"refresh=true""#),
        "{status:?}"
    );
    assert!(status.content.contains(r#""plan":null"#), "{status:?}");
    let bad = host
        .call_tool(&ws(), &id(), "claude", &claude(json!({ "refresh": 1 })))
        .await
        .unwrap();
    assert!(bad.is_error && bad.content.contains("boolean"), "{bad:?}");
    // `papote:plugin/provider`: relayed as `provider.status`, for the plugin's own id only.
    let own = host
        .call_tool(
            &ws(),
            &id(),
            "provider",
            &claude(json!({ "refresh": true })),
        )
        .await
        .unwrap();
    assert!(!own.is_error, "{own:?}");
    assert!(
        own.content.contains(r#""provider":"sandboxed""#)
            && own.content.contains(r#""detail":"refresh=true""#),
        "{own:?}"
    );
    let other = host
        .call_tool(
            &ws(),
            &id(),
            "provider",
            &claude(json!({ "provider": "mistral" })),
        )
        .await
        .unwrap();
    assert!(
        other.is_error && other.content.contains("reads only"),
        "{other:?}"
    );
    // Its `detect`: relayed as `provider.detect`, refused by the host without the grant.
    let detect = host
        .call_tool(&ws(), &id(), "provider_detect", &claude(json!({})))
        .await
        .unwrap();
    assert!(
        detect.is_error && detect.content.contains("not granted"),
        "{detect:?}"
    );
    // `papote:plugin/anthropic`: relayed as `anthropic.status`, answered by the same source.
    let anthropic = host
        .call_tool(&ws(), &id(), "anthropic", &claude(json!({})))
        .await
        .unwrap();
    assert!(!anthropic.is_error, "{anthropic:?}");
    assert_eq!(anthropic.content, r#"{"apiKey":"stored"}"#, "{anthropic:?}");
    // `papote:plugin/slots`: relayed as `slot.call`, judged by the core; this plugin offers no
    // slot, and another's is refused before anything is called.
    let ask = |slot: &str| json!({ "params": { "slot": slot, "args": {} } });
    let own = host
        .call_tool(&ws(), &id(), "slot", &ask("sandboxed.marks"))
        .await
        .unwrap();
    assert!(own.is_error, "{own:?}");
    assert!(
        own.content.contains("not a slot its plugin offers"),
        "{own:?}"
    );
    let other = host
        .call_tool(&ws(), &id(), "slot", &ask("files.save.transform"))
        .await
        .unwrap();
    assert!(
        other.content.contains("only the plugin that offers"),
        "{other:?}"
    );
    // `slots.contributions`: relayed as `slot.list`, judged by the core in the same way.
    let list = |slot: &str| json!({ "params": { "slot": slot } });
    let own = host
        .call_tool(&ws(), &id(), "slot_list", &list("sandboxed.panel"))
        .await
        .unwrap();
    assert!(own.is_error, "{own:?}");
    assert!(
        own.content.contains("not a slot its plugin offers"),
        "{own:?}"
    );
    let other = host
        .call_tool(&ws(), &id(), "slot_list", &list("dashboard.panel"))
        .await
        .unwrap();
    assert!(
        other.is_error && other.content.contains("only the plugin that offers"),
        "{other:?}"
    );
    let refused = host
        .call_tool(
            &ws(),
            &id(),
            "fetch",
            &json!({ "url": "http://example.org/" }),
        )
        .await
        .unwrap();
    assert!(refused.is_error, "{refused:?}");
    assert!(
        refused.content.contains("refused by the Papote sandbox"),
        "{refused:?}"
    );

    // The program sees the proxy with this start's credential...
    let ran = host
        .call_tool(
            &ws(),
            &id(),
            "run",
            &json!({ "program": name, "args": args }),
        )
        .await
        .unwrap();
    let url = ran
        .content
        .trim()
        .strip_prefix("Some(0)|")
        .unwrap_or_else(|| panic!("{ran:?}"))
        .to_owned();
    let address = proxy.handle().address();
    let credential = url
        .strip_prefix("http://papote:")
        .and_then(|rest| rest.strip_suffix(&format!("@{address}")))
        .unwrap_or_else(|| panic!("{url}"));
    // ...which the proxy takes for this plugin's allowlist.
    let auth = base64::engine::general_purpose::STANDARD.encode(format!("papote:{credential}"));
    let mut s = TcpStream::connect(address).await.unwrap();
    let head =
        format!("CONNECT localhost:{port} HTTP/1.1\r\nProxy-Authorization: Basic {auth}\r\n\r\n");
    s.write_all(head.as_bytes()).await.unwrap();
    let mut reply = [0u8; 39];
    s.read_exact(&mut reply).await.unwrap();
    assert!(
        reply.starts_with(b"HTTP/1.1 200"),
        "{}",
        String::from_utf8_lossy(&reply)
    );
    s.write_all(b"ping").await.unwrap();
    let mut echoed = [0u8; 9];
    s.read_exact(&mut echoed).await.unwrap();
    assert_eq!(&echoed, b"echo:ping");
    drop(s);
    let through = at_least(1, || proxied.lock().unwrap().clone()).await;
    assert_eq!(through[0].plugin.as_str(), "sandboxed");
    assert_eq!(through[0].workspace, ws());
    assert_eq!(through[0].outcome, ActivityOutcome::Allowed);

    // Every use reached the core's sink, named after the process, not the line; a run is
    // reported when it starts and when it ends.
    let seen = at_least(4, || recorded.activities()).await;
    let kinds: Vec<(ActivityInterface, ActivityOutcome)> =
        seen.iter().map(|a| (a.interface, a.outcome)).collect();
    assert_eq!(
        kinds,
        vec![
            (ActivityInterface::Secrets, ActivityOutcome::Allowed),
            (ActivityInterface::Http, ActivityOutcome::Refused),
            (ActivityInterface::Process, ActivityOutcome::Allowed),
            (ActivityInterface::Process, ActivityOutcome::Allowed),
        ]
    );
    assert!(seen.iter().all(|a| a.plugin == id() && a.workspace == ws()));

    // A tool that fails after its secret read was answered "locked" is marked so, by the host;
    // the calls above, which met no locked store, are not.
    let locked = host
        .call_tool(&ws(), &id(), "secret", &json!({ "id": "locked" }))
        .await
        .unwrap();
    assert!(locked.is_error && locked.secret_store_locked, "{locked:?}");
    assert!(!secret.secret_store_locked && !refused.secret_store_locked);
    let after = host
        .call_tool(&ws(), &id(), "settings", &json!({}))
        .await
        .unwrap();
    assert!(!after.secret_store_locked, "{after:?}");

    // Removing the plugin withdraws its credential.
    host.set_added(&ws(), vec![]);
    let mut s = TcpStream::connect(address).await.unwrap();
    s.write_all(head.as_bytes()).await.unwrap();
    let mut status = [0u8; 12];
    s.read_exact(&mut status).await.unwrap();
    assert_eq!(&status, b"HTTP/1.1 407");
}
