//! What the person allows reaches a running runner at once (wiki: Plugin sandbox › Refusals
//! and the card): a refusal a grant would cure is reported `notGranted` and `inToolCall`;
//! **Allow once** (the host's `set_allowed_once`) lets the same secret, program and host
//! through on the next call, without a restart, and withdrawing it refuses them again.

// Test helpers panic on a broken setup: that is a failing test, as an unwrap in a #[test] is.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use crate::host_lab;

use async_trait::async_trait;
use host_lab::{Lab, built_runner, id, slow_timeouts, ws};
use papote_core::plugin::PluginHost;
use papote_core::plugin::activity::{ActivityInterface, ActivityOutcome};
use papote_core::plugin::live_grant::Allowances;
use papote_core::plugin::names::PluginId;
use papote_core::plugin::secrets::SecretSource;
use papote_plugin_host::{Sandbox, Secrets};
use serde_json::json;
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

struct OneSecret;

#[async_trait]
impl SecretSource for OneSecret {
    async fn read(
        &self,
        _workspace: &papote_core::ids::WorkspaceSlug,
        plugin: &PluginId,
        id: &str,
    ) -> Result<Option<String>, papote_core::plugin::secrets::SecretReadError> {
        Ok((plugin.as_str() == "sandboxed" && id == "token").then(|| "s3cret".to_owned()))
    }
}

/// The platform shell's granted name, path and arguments that print `ok`.
fn shell() -> (&'static str, PathBuf, Vec<&'static str>) {
    if cfg!(windows) {
        let root = std::env::var("SystemRoot").unwrap_or_else(|_| r"C:\Windows".into());
        let path = PathBuf::from(format!(r"{root}\System32\cmd.exe"));
        ("cmd", path, vec!["/D", "/C", "echo ok"])
    } else {
        ("sh", PathBuf::from("/bin/sh"), vec!["-c", "echo ok"])
    }
}

#[tokio::test]
async fn allow_once_reaches_the_running_runner_and_is_withdrawn() {
    // A loopback server that answers every request with `ok`.
    let listener = tokio::net::TcpListener::bind(("127.0.0.1", 0))
        .await
        .unwrap();
    let port = listener.local_addr().unwrap().port();
    tokio::spawn(async move {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        while let Ok((mut s, _)) = listener.accept().await {
            tokio::spawn(async move {
                let mut buf = [0u8; 2048];
                let _ = s.read(&mut buf).await;
                let reply = b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\nConnection: close\r\n\r\nok";
                let _ = s.write_all(reply).await;
            });
        }
    });
    let host_entry = format!("http://localhost:{port}");
    let url = format!("{host_entry}/x");
    let (program, path, args) = shell();
    let lab = Lab::with_permissions(json!({}));
    let sandbox = Sandbox {
        runner: built_runner(),
        app_data: lab.app_data(),
        home: None,
        proxy: None,
        secrets: Secrets(Arc::new(OneSecret)),
        claude: Default::default(),
        providers: Default::default(),
        browser: Default::default(),
        terminal: Default::default(),
        run: Default::default(),
    };
    let (host, recorded) = lab.host_in(sandbox, slow_timeouts(), |_| {});
    let call = |tool: &'static str, input: serde_json::Value| {
        let host = host.clone();
        async move { host.call_tool(&ws(), &id(), tool, &input).await.unwrap() }
    };
    let secret = || call("secret", json!({ "id": "token" }));
    let run = || call("run", json!({ "program": program, "args": args }));
    let fetch = || call("fetch", json!({ "url": url }));
    let refused = |out: &papote_core::plugin::mcp::ToolOutcome| out.is_error;

    assert!(refused(&secret().await), "secret refused first");
    assert!(refused(&run().await), "program refused first");
    assert!(refused(&fetch().await), "host refused first");
    let mut seen = Vec::new();
    for _ in 0..200 {
        seen = recorded.activities();
        if seen.len() >= 3 {
            break;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    let refusals: Vec<_> = seen
        .iter()
        .filter(|a| a.outcome == ActivityOutcome::Refused)
        .map(|a| (a.interface, a.not_granted, a.in_tool_call))
        .collect();
    assert_eq!(
        refusals,
        vec![
            (ActivityInterface::Secrets, true, true),
            (ActivityInterface::Process, true, true),
            (ActivityInterface::Http, true, true),
        ]
    );

    host.set_allowed_once(
        &ws(),
        &id(),
        Allowances {
            network: vec![host_entry.clone()],
            programs: BTreeMap::from([(program.to_owned(), Some(path.clone()))]),
            secrets: vec!["token".into()],
        },
    );
    assert_eq!(secret().await.content, "s3cret");
    let ran = run().await;
    assert!(ran.content.contains("ok"), "{ran:?}");
    let fetched = fetch().await;
    assert!(
        !fetched.content.contains("refused by the Papote sandbox"),
        "{fetched:?}"
    );

    host.set_allowed_once(&ws(), &id(), Allowances::default());
    assert!(refused(&secret().await), "withdrawn");
    assert!(refused(&run().await), "withdrawn");
}
