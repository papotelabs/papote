//! A wasm plugin's timer through the host end to end (wiki: Plugin runtime › As built: timers):
//! what the component pushes on its ticks reaches the core's sink as `view.event`s with no call
//! under way, and ticks are not a use: the idle stop still stops a plugin that only ticks, and
//! its ticks end with it.

use std::time::{Duration, Instant};

use papote_core::plugin::PluginHost;
use papote_core::plugin::view::PluginState;
use papote_plugin_host::Sandbox;
use serde_json::json;

use crate::host_lab::{Lab, built_runner, id, slow_timeouts, ws};

#[tokio::test]
async fn ticks_reach_the_core_unasked_and_do_not_hold_off_the_idle_stop() {
    let lab = Lab::new();
    let sandbox = Sandbox {
        runner: built_runner(),
        app_data: lab.app_data(),
        home: None,
        proxy: None,
        secrets: Default::default(),
        claude: Default::default(),
        providers: Default::default(),
        browser: Default::default(),
        terminal: Default::default(),
        run: Default::default(),
    };
    let (host, sink) = lab.host_in(sandbox, slow_timeouts(), |_| {});
    let ticked = || {
        sink.events()
            .into_iter()
            .filter(|e| e.name == "ticked" && e.plugin == id())
            .count()
    };

    let set = host
        .call_tool(
            &ws(),
            &id(),
            "timer_set",
            &json!({ "id": "feed", "every_ms": 50 }),
        )
        .await
        .unwrap();
    assert_eq!(set.content, "set", "{set:?}");

    // No call under way: the ticks' events come anyway.
    let end = Instant::now() + Duration::from_secs(10);
    while ticked() < 4 {
        assert!(Instant::now() < end, "only {} ticks", ticked());
        tokio::time::sleep(Duration::from_millis(50)).await;
    }

    // Nothing but the timer keeps it busy: it stops when idle, and its ticks with it.
    host.set_idle_stop(&ws(), Some(Duration::from_millis(400)));
    let end = Instant::now() + Duration::from_secs(10);
    while host.snapshot(&ws()).get("sandboxed").unwrap().state != PluginState::StoppedIdle {
        assert!(Instant::now() < end, "still running while it only ticks");
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    let at_stop = ticked();
    tokio::time::sleep(Duration::from_millis(400)).await;
    assert_eq!(ticked(), at_stop, "a stopped plugin does not tick");
}
