//! `terminal.sessions_changed`, against a real plugin process (Node on the PATH): `listener`
//! records what the core sends it. Granted `terminal`, it hears its sessions' counts at each
//! start and on each change; not granted, nothing.

use papote_core::fakes::{CountingIds, RecordingSink};
use papote_core::ids::WorkspaceSlug;
use papote_core::plugin::PluginHost;
use papote_core::plugin::added::PluginGrant;
use papote_core::plugin::host::HostCapability;
use papote_core::plugin::names::PluginId;
use papote_core::time::Timestamp;
use papote_plugin_host::{Catalog, Host, Sandbox, TerminalLink, Terminals, Timeouts};
use papote_terminal::emulator::TermSize;
use papote_terminal::profiles::{Detected, Profile, ProfileId, ProfileSource};
use papote_terminal::session::{Close, Limits, NewSession, Owner, Session, Share};
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

const METHOD: &str = "terminal.sessions_changed";

fn ws() -> WorkspaceSlug {
    WorkspaceSlug::parse("dev").unwrap()
}

fn plugin() -> PluginId {
    PluginId::parse("listener").unwrap()
}

/// The listener added to `dev`, granted `terminal` when `granted`, on a host whose sandbox
/// holds `terminals` (the runner is never started: the listener is native).
fn host(scratch: &Path, terminals: &Arc<Terminals>, granted: bool) -> Host {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/counts");
    let (catalog, warnings) = Catalog::load(&[dir]);
    assert!(warnings.is_empty(), "{warnings:?}");
    let sandbox = Sandbox {
        runner: scratch.join("runner.exe"),
        app_data: scratch.join("app"),
        home: None,
        proxy: None,
        secrets: Default::default(),
        claude: Default::default(),
        providers: Default::default(),
        browser: Default::default(),
        terminal: TerminalLink::new(terminals.clone()),
        run: Default::default(),
    };
    let host = Host::with_sandbox(
        catalog,
        Arc::new(RecordingSink::default()),
        "0.0.0-test",
        Timeouts::default(),
        Some(sandbox),
    );
    let mut grant = PluginGrant::of(host.found().get("listener").unwrap(), Timestamp(0));
    if granted {
        grant.permissions.host = vec![HostCapability::Terminal];
    }
    host.set_added(&ws(), vec![grant]);
    host
}

/// A session of the person's, running `cmd` or `sh`, in the listener's registry.
async fn open(terminals: &Terminals, dir: &Path) -> Arc<Session> {
    let argv = if cfg!(windows) {
        vec![std::env::var("ComSpec").unwrap_or(r"C:\Windows\System32\cmd.exe".into())]
    } else {
        vec!["/bin/sh".to_owned()]
    };
    let new = NewSession {
        profile: Profile {
            id: ProfileId::new("sh"),
            name: "Shell".into(),
            icon: "terminal".into(),
            argv,
            env: BTreeMap::new(),
            source: ProfileSource::Detected,
        },
        cwd: dir.to_path_buf(),
        size: TermSize::new(80, 24),
        owner: Owner::Person,
        name: None,
        share: Share::None,
    };
    let sessions = terminals.sessions(&ws(), &plugin());
    sessions.create(new, Limits::default()).await.unwrap()
}

/// The params of the counts the listener heard (starting it when it is not running).
async fn counts(host: &Host) -> Vec<Value> {
    let all = host
        .call_handler(&ws(), "listener", "heard", json!({}))
        .await
        .unwrap();
    all.as_array()
        .unwrap()
        .iter()
        .filter(|n| n["method"] == METHOD)
        .map(|n| n["params"].clone())
        .collect()
}

/// The counts heard, once the last of them is `last` (5 s at most).
async fn heard_last(host: &Host, last: Value) -> Vec<Value> {
    let until = Instant::now() + Duration::from_secs(5);
    loop {
        let heard = counts(host).await;
        if heard.last() == Some(&last) || Instant::now() > until {
            return heard;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
}

fn params(running: usize, ended: usize) -> Value {
    json!({ "v": 1, "running": running, "ended": ended })
}

#[tokio::test(flavor = "multi_thread")]
async fn a_start_hears_the_counts_now_then_each_change() {
    let dir = tempfile::tempdir().unwrap();
    let terminals = Arc::new(Terminals::with_profiles(
        Arc::new(CountingIds::default()),
        Detected::default(),
    ));
    let host = host(dir.path(), &terminals, true);
    let first = open(&terminals, dir.path()).await;

    assert_eq!(
        heard_last(&host, params(1, 0)).await,
        [params(1, 0)],
        "a start hears the session opened before it"
    );
    open(&terminals, dir.path()).await;
    assert_eq!(
        heard_last(&host, params(2, 0)).await.last(),
        Some(&params(2, 0))
    );
    let sessions = terminals.sessions(&ws(), &plugin());
    sessions.close(first.id(), Close::Kill).await.unwrap();
    assert_eq!(
        heard_last(&host, params(1, 0)).await.last(),
        Some(&params(1, 0))
    );

    // A restarted process is not stale: it hears the counts at once.
    host.restart(&ws(), "listener").await.unwrap();
    assert_eq!(heard_last(&host, params(1, 0)).await, [params(1, 0)]);

    terminals.end_all().await;
    host.shutdown().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_plugin_not_granted_terminal_hears_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let terminals = Arc::new(Terminals::with_profiles(
        Arc::new(CountingIds::default()),
        Detected::default(),
    ));
    let host = host(dir.path(), &terminals, false);
    assert_eq!(counts(&host).await, Vec::<Value>::new());
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert_eq!(counts(&host).await, Vec::<Value>::new());
    assert!(
        terminals.existing(&ws(), &plugin()).is_none(),
        "no registry is made for it"
    );
    host.shutdown().await;
}
