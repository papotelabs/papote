//! A native (power) plugin answers each message in its own task: the host sends a view's
//! handler call while a tool call to the same process is still open, and both complete. And a
//! view's handler call that asked for progress, and reports it (`notifications/progress` with
//! the token of its `_meta.progressToken`), runs past the handler timeout as long as it reports,
//! times out a window after its last report, and never past the cap; its reports reach the
//! view's sink. One that did not ask gets no token and the fixed timeout.
//! Node must be on the PATH: the plugin is the `progress/waiter` fixture.

use papote_core::plugin::added::PluginGrant;
use papote_core::plugin::handler_progress::{HandlerProgress, ProgressSink};
use papote_core::plugin::names::PluginId;
use papote_core::plugin::{ConversationRef, PluginError, PluginHost};
use papote_core::time::Timestamp;
use papote_core::{fakes::RecordingSink, ids::ConversationId, ids::WorkspaceSlug};
use papote_plugin_host::{Catalog, Host, Sandbox, Timeouts};
use serde_json::{Value, json};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

struct World {
    host: Host,
    _dir: tempfile::TempDir,
}

fn ws() -> WorkspaceSlug {
    WorkspaceSlug::parse("dev").unwrap()
}

/// A world whose handler calls may be silent `handler` long and run `cap` at most.
fn world(handler: Duration, cap: Duration) -> World {
    let fixtures = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/progress");
    let (catalog, warnings) = Catalog::load(&[fixtures]);
    assert!(warnings.is_empty(), "{warnings:?}");
    let dir = tempfile::tempdir().unwrap();
    let sandbox = Sandbox {
        runner: dir.path().join("no-runner"),
        app_data: dir.path().join("app"),
        home: None,
        proxy: None,
        secrets: Default::default(),
        claude: Default::default(),
        providers: Default::default(),
        browser: Default::default(),
        terminal: Default::default(),
        run: Default::default(),
    };
    let timeouts = Timeouts {
        handler,
        handler_progress_cap: cap,
        ..Timeouts::default()
    };
    let activity = Arc::new(RecordingSink::default());
    let host = Host::with_sandbox(catalog, activity, "0.0.0-test", timeouts, Some(sandbox));
    let grants: Vec<PluginGrant> = host
        .found()
        .valid
        .iter()
        .map(|m| PluginGrant::of(m, Timestamp(0)))
        .collect();
    host.set_added(&ws(), grants);
    World { host, _dir: dir }
}

/// A sink that keeps what it gets, as the view would.
fn recorder() -> (ProgressSink, Arc<Mutex<Vec<HandlerProgress>>>) {
    let got: Arc<Mutex<Vec<HandlerProgress>>> = Arc::default();
    let into = got.clone();
    (Arc::new(move |p| into.lock().unwrap().push(p)), got)
}

impl World {
    async fn view(
        &self,
        handler: &str,
        args: Value,
        sink: ProgressSink,
    ) -> Result<Value, PluginError> {
        self.host
            .call_view_with_progress(&ws(), "waiter", None, handler, args, sink)
            .await
    }
}

#[tokio::test]
async fn a_views_call_reaches_the_process_while_its_tool_call_waits_on_it() {
    let w = world(Duration::from_secs(15), Duration::from_secs(600));
    let id = ConversationId::parse("c_01JD3X9A2K0000000000000000").unwrap();
    let plugin = PluginId::parse("waiter").unwrap();
    let tool = async {
        let caller = ConversationRef {
            id: &id,
            title: "Wait",
        };
        w.host
            .call_tool_titled(caller, None, &ws(), &plugin, "wait_for_release", &json!({}))
            .await
            .unwrap()
    };
    let view = async {
        // The tool call may not have reached the process yet: release until one was waiting.
        let started = Instant::now();
        loop {
            let (sink, _) = recorder();
            let done = w
                .view("release", json!({ "value": "the view" }), sink)
                .await
                .unwrap();
            if done["released"] == 1 {
                return done;
            }
            assert!(
                started.elapsed() < Duration::from_secs(20),
                "no tool call ever waited"
            );
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
    };
    let both = tokio::time::timeout(Duration::from_secs(40), async { tokio::join!(tool, view) });
    let (outcome, released) = both.await.expect("both calls completed");
    assert!(!outcome.is_error, "{}", outcome.content);
    assert_eq!(outcome.content, "released by the view");
    assert_eq!(released, json!({ "released": 1 }));
}

#[tokio::test]
async fn a_handler_that_reports_progress_runs_past_its_timeout_and_the_view_hears_it() {
    // As a report each 10 s for 40 s under the 15 s timeout, scaled down.
    let w = world(Duration::from_millis(1_500), Duration::from_secs(600));
    let (sink, got) = recorder();
    let started = Instant::now();
    let done = w
        .view("work", json!({ "everyMs": 1_000, "forMs": 4_000 }), sink)
        .await
        .unwrap();
    assert_eq!(done, json!({ "done": true, "reports": 4 }));
    assert!(started.elapsed() >= Duration::from_secs(4));
    let got = got.lock().unwrap();
    let steps: Vec<f64> = got.iter().map(|p| p.progress).collect();
    assert_eq!(
        steps,
        [1.0, 2.0, 3.0, 4.0],
        "each report, none of the stray token's"
    );
    assert_eq!(got[3].total, Some(4.0));
    assert_eq!(got[3].message.as_deref(), Some("step 4 of 4"));
}

#[tokio::test]
async fn a_handler_that_stops_reporting_times_out_a_window_after_its_last_report() {
    let w = world(Duration::from_millis(1_500), Duration::from_secs(600));
    let (sink, got) = recorder();
    let started = Instant::now();
    let ended = w
        .view("stall", json!({ "everyMs": 1_000, "reports": 2 }), sink)
        .await;
    let took = started.elapsed();
    let Err(PluginError::Timeout(words)) = ended else {
        panic!("{ended:?}");
    };
    assert!(
        words.contains("no answer nor progress within 1 s"),
        "{words}"
    );
    // The last report came at about 2 s; the call ended 1.5 s later, not 1.5 s after it began.
    assert!(took >= Duration::from_millis(3_300), "{took:?}");
    assert!(took < Duration::from_secs(8), "{took:?}");
    assert_eq!(got.lock().unwrap().len(), 2);
}

#[tokio::test]
async fn the_cap_ends_a_handler_however_much_it_reports() {
    let w = world(Duration::from_millis(1_500), Duration::from_millis(2_500));
    let (sink, _) = recorder();
    let started = Instant::now();
    let ended = w
        .view("work", json!({ "everyMs": 400, "forMs": 20_000 }), sink)
        .await;
    let took = started.elapsed();
    let Err(PluginError::Timeout(words)) = ended else {
        panic!("{ended:?}");
    };
    assert!(
        words.contains("the most a call reporting progress may run"),
        "{words}"
    );
    assert!(took >= Duration::from_millis(2_500), "{took:?}");
    assert!(took < Duration::from_secs(8), "{took:?}");
}

#[tokio::test]
async fn only_a_views_call_that_asks_for_progress_carries_a_token() {
    let w = world(Duration::from_secs(15), Duration::from_secs(600));
    let (sink, _) = recorder();
    let args = json!({ "_meta": { "progressToken": "forged", "trace": 1 } });
    let meta = w.view("meta", args, sink).await.unwrap();
    assert!(
        meta["progressToken"].is_u64(),
        "the host's own token: {meta}"
    );
    assert_eq!(meta["trace"], 1, "the view's other keys stay");
    // A view's call that did not ask is sent as before: no `_meta` a strict plugin would refuse.
    let plain = w
        .host
        .call_view(&ws(), "waiter", None, "meta", json!({}))
        .await
        .unwrap();
    assert_eq!(plain, Value::Null);
    // Nor does the core's own call (a status item, a slot contributor).
    let core = w
        .host
        .call_handler(&ws(), "waiter", "meta", json!({}))
        .await
        .unwrap();
    assert_eq!(core, Value::Null);
}

#[tokio::test]
async fn a_views_call_that_did_not_ask_keeps_the_fixed_timeout_whatever_it_reports() {
    let w = world(Duration::from_millis(1_500), Duration::from_secs(600));
    // Started first: the process's own start (seconds on a loaded runner) is not the call's.
    let warm = w
        .host
        .call_handler(&ws(), "waiter", "meta", json!({}))
        .await;
    assert_eq!(warm.unwrap(), Value::Null);
    let started = Instant::now();
    let ended = w
        .host
        .call_view(
            &ws(),
            "waiter",
            None,
            "work",
            json!({ "everyMs": 500, "forMs": 4_000 }),
        )
        .await;
    let Err(PluginError::Timeout(words)) = ended else {
        panic!("{ended:?}");
    };
    assert!(words.contains("no answer within 1 s"), "{words}");
    assert!(started.elapsed() < Duration::from_secs(3));
}
