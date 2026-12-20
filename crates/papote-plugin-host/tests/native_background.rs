//! A plugin backend's background activities (`background.begin`, `.update`, `.end`), from a
//! native plugin's process to the registry the server bound: they are the plugin's in its
//! workspace whatever it says, capped, and ended with the process when it crashes. The host's
//! own "Starting…" shows while the plugin starts and is gone once it runs.
//! Node must be on the PATH: the plugin is the `background/worker` fixture.

use papote_core::background::{
    BackgroundActivity, BackgroundRegistry, BackgroundSource, MAX_PER_PLUGIN, PapotePart,
};
use papote_core::fakes::{CountingIds, FakeClock, RecordingSink};
use papote_core::ids::WorkspaceSlug;
use papote_core::plugin::PluginHost;
use papote_core::plugin::added::PluginGrant;
use papote_core::plugin::names::PluginId;
use papote_core::time::Timestamp;
use papote_core::view::Topic;
use papote_plugin_host::{Catalog, Host};
use serde_json::{Value, json};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

struct World {
    host: Host,
    registry: Arc<BackgroundRegistry>,
    sink: Arc<RecordingSink>,
}

fn ws() -> WorkspaceSlug {
    WorkspaceSlug::parse("dev").unwrap()
}

fn world() -> World {
    let fixtures = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/background");
    let (catalog, warnings) = Catalog::load(&[fixtures]);
    assert!(warnings.is_empty(), "{warnings:?}");
    let sink = Arc::new(RecordingSink::default());
    let host = Host::new(catalog, sink.clone(), "0.0.0-test");
    let registry = BackgroundRegistry::new(
        Arc::new(FakeClock::default()),
        Arc::new(CountingIds::default()),
        sink.clone(),
    );
    host.set_background(registry.clone());
    let grants: Vec<PluginGrant> = host
        .found()
        .valid
        .iter()
        .map(|m| PluginGrant::of(m, Timestamp(0)))
        .collect();
    host.set_added(&ws(), grants);
    World {
        host,
        registry,
        sink,
    }
}

impl World {
    async fn send(&self, method: &str, params: Value) {
        let args = json!({ "method": method, "params": params });
        self.host
            .call_handler(&ws(), "worker", "send", args)
            .await
            .unwrap();
    }

    /// The plugin's own activities running now.
    fn declared(&self) -> Vec<BackgroundActivity> {
        let slots = self.registry.snapshot().slots;
        slots
            .into_iter()
            .flatten()
            .filter(|a| matches!(a.source, BackgroundSource::Plugin { .. }))
            .collect()
    }

    /// Waits up to 10 s until the plugin's activities are as `want` says: a notification is
    /// read after the answer of the call that sent it.
    async fn until(&self, what: &str, want: impl Fn(&[BackgroundActivity]) -> bool) {
        let end = Instant::now() + Duration::from_secs(10);
        while !want(&self.declared()) {
            assert!(Instant::now() < end, "{what}: {:?}", self.declared());
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    }
}

#[tokio::test]
async fn a_backend_declares_changes_and_ends_its_own_activities() {
    let w = world();
    // The workspace and the source it claims are not its to say.
    let forged = json!({ "id": "fetch", "label": "Fetching origin", "workspace": "other",
        "source": { "kind": "papote", "part": "core" }, "estimate": { "remainingMs": 4000 } });
    w.send("background.begin", forged).await;
    w.until("begun", |a| a.len() == 1).await;
    let shown = w.declared().remove(0);
    assert_eq!(shown.label, "Fetching origin");
    assert_eq!(shown.workspace, Some(ws()));
    let worker = PluginId::parse("worker").unwrap();
    assert_eq!(shown.source, BackgroundSource::plugin(worker));
    assert!(shown.expected_end_at.is_some());

    let update = json!({ "id": "fetch", "label": "Fetching origin 2/3", "progress": 0.66,
        "estimate": null });
    w.send("background.update", update).await;
    let updated = |a: &[BackgroundActivity]| a.first().is_some_and(|a| a.progress == Some(0.66));
    w.until("updated", updated).await;
    let shown = w.declared().remove(0);
    assert_eq!(shown.label, "Fetching origin 2/3");
    assert_eq!(shown.expected_end_at, None);

    // An end of a name it never began changes nothing; its own ends it.
    w.send("background.end", json!({ "id": "other" })).await;
    w.send("background.end", json!({ "id": "fetch" })).await;
    w.until("ended", <[BackgroundActivity]>::is_empty).await;

    // While it started, the host showed it starting; that ended with the start.
    let started = w.sink.ops().into_iter().any(|(topic, op)| {
        topic == Topic::Background
            && serde_json::to_value(&op).unwrap()["value"]["label"] == "Starting the Worker plugin"
    });
    assert!(started, "the start was shown");
    let host_part = BackgroundSource::papote(PapotePart::PluginHost);
    let left = w.registry.snapshot().slots;
    assert!(left.iter().flatten().all(|a| a.source != host_part));
}

#[tokio::test]
async fn a_backend_cannot_flood_the_tray_and_a_crash_ends_what_it_left() {
    let w = world();
    let args = json!({ "count": MAX_PER_PLUGIN + 12 });
    w.host
        .call_handler(&ws(), "worker", "flood", args)
        .await
        .unwrap();
    // One more, read after all the flood's: once it shows (or is refused), the flood was read.
    w.send("background.end", json!({ "id": "job-0" })).await;
    w.send("background.begin", json!({ "id": "last", "label": "Last" }))
        .await;
    w.until("the flood read", |a| a.iter().any(|a| a.label == "Last"))
        .await;
    assert_eq!(w.declared().len(), MAX_PER_PLUGIN);

    // It crashes with its activities running: none is left.
    let crashed = w
        .host
        .call_handler(&ws(), "worker", "crash", json!({}))
        .await;
    assert!(crashed.is_err());
    w.until("the crash", <[BackgroundActivity]>::is_empty).await;
}
