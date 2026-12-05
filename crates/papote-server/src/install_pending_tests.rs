//! Plans kept for `plugin.install`: taken once, expired after their time with their candidate
//! folder removed, and the oldest dropped past the cap.

// A broken test setup panics: that is a failing test.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use super::*;
use papote_core::fakes::{CountingIds, FakeClock};
use papote_core::plugin::install_package::InstallFromMode;
use papote_core::plugin::install_plan::InstallScope;
use papote_plugin_host::InstalledStore;
use papote_plugin_host::installed::Incoming;
use std::path::Path;

/// A plan of a folder plugin under `tmp`, its package read into a candidate.
fn pending(tmp: &Path, n: usize) -> Pending {
    let src = tmp.join(format!("src-{n}"));
    std::fs::create_dir_all(&src).unwrap();
    let m = serde_json::json!({ "id": "notes", "name": "Notes", "version": "1.0.0", "api": 1 });
    std::fs::write(src.join("plugin.json"), m.to_string()).unwrap();
    let package = Incoming::new(&tmp.join("data"))
        .read(&src, InstallFromMode::Copy)
        .unwrap();
    let store = InstalledStore::new(&tmp.join("data"));
    let (found, local) = (Default::default(), Default::default());
    let scope = InstallScope {
        found: &found,
        local: &local,
        papote_version: "0.1.0",
        papote_range: None,
    };
    let plan = store.plan(&package.candidate, &scope).unwrap();
    Pending {
        package,
        plan,
        papote_range: None,
    }
}

fn installs(ttl: Duration) -> Arc<PendingInstalls> {
    PendingInstalls::with_ttl(
        Arc::new(FakeClock::default()),
        Arc::new(CountingIds::default()),
        ttl,
    )
}

#[tokio::test]
async fn a_plan_is_taken_once() {
    let tmp = tempfile::tempdir().unwrap();
    let installs = installs(PLAN_TTL);
    let (id, _) = installs.keep(pending(tmp.path(), 0));
    assert!(installs.take(&id).is_some());
    assert!(installs.take(&id).is_none());
}

#[tokio::test]
async fn an_expired_plan_is_gone_with_its_candidate() {
    let tmp = tempfile::tempdir().unwrap();
    let installs = installs(Duration::from_millis(20));
    let p = pending(tmp.path(), 0);
    let staged = p.package.staged().to_owned();
    let (id, expires) = installs.keep(p);
    assert_eq!(expires, Timestamp(FakeClock::default().now().0 + 20));
    for _ in 0..200 {
        if !staged.exists() {
            break;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    assert!(installs.take(&id).is_none());
    assert!(!staged.exists(), "the candidate folder is removed");
}

#[tokio::test]
async fn past_the_cap_the_oldest_plan_goes_first() {
    let tmp = tempfile::tempdir().unwrap();
    let installs = installs(PLAN_TTL);
    let ids: Vec<InstallPlanId> = (0..=MAX_PENDING)
        .map(|n| installs.keep(pending(tmp.path(), n)).0)
        .collect();
    assert_eq!(installs.len(), MAX_PENDING);
    assert!(installs.take(&ids[0]).is_none());
    assert!(installs.take(&ids[MAX_PENDING]).is_some());
}
