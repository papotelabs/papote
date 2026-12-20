//! The terminals end with their plugin's removal from the workspace and with the server; a
//! creation that finishes after the removal does not outlive it.

// A broken test setup panics: that is a failing test.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use super::*;
use crate::catalog::Catalog;
use crate::host::{Host, Timeouts};
use crate::sandbox::Sandbox;
use papote_core::fakes::{CountingIds, RecordingSink};
use papote_core::plugin::PluginHost;
use papote_core::plugin::added::PluginGrant;
use papote_core::time::Timestamp;
use papote_terminal::emulator::TermSize;
use papote_terminal::profiles::{Profile, ProfileId, ProfileSource};
use papote_terminal::session::{Limits, NewSession, Owner, Session, Share};
use std::collections::BTreeMap;
use std::path::Path;
use std::time::Duration;

fn ws() -> WorkspaceSlug {
    WorkspaceSlug::parse("dev").unwrap()
}

fn plugin() -> PluginId {
    PluginId::parse("terminal").unwrap()
}

fn terminals() -> Arc<Terminals> {
    Arc::new(Terminals::with_profiles(
        Arc::new(CountingIds::default()),
        Detected::default(),
    ))
}

/// A session of the person's in `dir`, running `cmd` or `sh`.
async fn start(terminals: &Terminals, dir: &Path) -> Arc<Session> {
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

async fn ends(session: &Session) {
    tokio::time::timeout(Duration::from_secs(20), session.ended())
        .await
        .expect("the session did not end");
}

#[tokio::test(flavor = "multi_thread")]
async fn ending_a_plugins_terminals_ends_its_sessions_only() {
    let dir = tempfile::tempdir().unwrap();
    let terminals = terminals();
    let session = start(&terminals, dir.path()).await;
    let other = PluginId::parse("other").unwrap();
    let kept = terminals.sessions(&ws(), &other);
    let held = terminals.sessions(&ws(), &plugin());
    assert!(terminals.is_current(&ws(), &plugin(), &held));

    terminals.end(&ws(), &plugin()).await;
    ends(&session).await;
    assert!(terminals.existing(&ws(), &plugin()).is_none());
    assert!(
        !terminals.is_current(&ws(), &plugin(), &held),
        "a late creation sees it"
    );
    assert!(terminals.is_current(&ws(), &other, &kept));

    let again = start(&terminals, dir.path()).await;
    terminals.end_all().await;
    ends(&again).await;
    assert!(terminals.existing(&ws(), &other).is_none());
}

#[tokio::test(flavor = "multi_thread")]
async fn removing_the_plugin_from_the_workspace_ends_its_terminals() {
    let dir = tempfile::tempdir().unwrap();
    let folder = dir.path().join("plugins/terminal");
    std::fs::create_dir_all(&folder).unwrap();
    let m = serde_json::json!({ "id": "terminal", "name": "Terminal", "version": "1.0.0",
        "api": 1 });
    std::fs::write(folder.join("plugin.json"), m.to_string()).unwrap();
    let (catalog, warnings) = Catalog::load(&[dir.path().join("plugins")]);
    assert!(warnings.is_empty(), "{warnings:?}");
    let terminals = terminals();
    let sandbox = Sandbox {
        runner: dir.path().join("runner.exe"),
        app_data: dir.path().join("app"),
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
    let grant = PluginGrant::of(&host.found().valid[0], Timestamp(0));
    host.set_added(&ws(), vec![grant.clone()]);
    let session = start(&terminals, dir.path()).await;

    host.set_added(&ws(), vec![grant]);
    assert!(
        terminals.existing(&ws(), &plugin()).is_some(),
        "still added"
    );
    host.set_added(&ws(), Vec::new());
    ends(&session).await;
    assert!(terminals.existing(&ws(), &plugin()).is_none());

    let late = start(&terminals, dir.path()).await;
    host.shutdown().await;
    ends(&late).await;
}

/// A machine with nothing on it, counting how often detection looks at it.
#[derive(Default)]
struct CountingSystem {
    looks: std::sync::atomic::AtomicUsize,
}

#[async_trait::async_trait]
impl papote_terminal::profiles::System for CountingSystem {
    fn env_var(&self, _: &str) -> Option<String> {
        self.looks
            .fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        None
    }
    async fn is_executable_file(&self, _: &Path) -> bool {
        false
    }
    async fn is_file(&self, _: &Path) -> bool {
        false
    }
    async fn canonical(&self, _: &Path) -> Option<std::path::PathBuf> {
        None
    }
    async fn read_to_string(&self, _: &Path) -> Option<String> {
        None
    }
    async fn read_dir_names(&self, _: &Path) -> Vec<String> {
        Vec::new()
    }
    async fn probe(&self, _: &Path, _: &[&str], _: Duration) -> Option<Vec<u8>> {
        None
    }
}

/// Any granted caller may ask `refresh`: a burst of them detects once.
#[tokio::test]
async fn a_refresh_right_after_a_detection_answers_that_one() {
    let system = Arc::new(CountingSystem::default());
    let terminals = Terminals::with_source(
        Arc::new(CountingIds::default()),
        Source::Machine(
            system.clone(),
            papote_terminal::profiles::Platform::current(),
        ),
    );
    let looks = || system.looks.load(std::sync::atomic::Ordering::Relaxed);
    terminals.profiles(true).await;
    let once = looks();
    assert!(once > 0, "the first use detects");
    for _ in 0..5 {
        terminals.profiles(true).await;
    }
    assert_eq!(
        looks(),
        once,
        "no detection again within {REDETECT_AFTER:?}"
    );
}
