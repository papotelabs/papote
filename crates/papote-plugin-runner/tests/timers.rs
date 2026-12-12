//! `papote:plugin/timers` through the runner (wiki: Plugin runtime › As built: timers): a timer
//! the component sets has the runner hand it `papote/timer` on its own clock, between the core's
//! messages, and what it pushes then reaches the core with no call; clearing stops it; a bad
//! timer is refused; a component started again loses its timers.

use std::time::Duration;

use serde_json::{Value, json};

use crate::common::{Lab, Runner, is_error, text};

/// The `ticked` events pushed by the test plugin's ticks of timer `id`, in order: their `n`.
fn ticks(r: &Runner, id: &str) -> Vec<u64> {
    r.notifications
        .iter()
        .filter(|n| n["method"] == "view.event" && n["params"]["name"] == "ticked")
        .filter(|n| n["params"]["data"]["id"] == id)
        .filter_map(|n| n["params"]["data"]["n"].as_u64())
        .collect()
}

#[tokio::test]
async fn a_timer_pushes_on_the_plugins_own_clock_until_cleared() {
    let lab = Lab::new();
    let mut r = Runner::start(&lab.config()).await;
    r.request("initialize", json!({})).await;
    let set = r
        .tool("timer_set", json!({ "id": "log.tick", "every_ms": 50 }))
        .await;
    assert_eq!(text(&set), "set", "{set}");

    // No call at all: the ticks come anyway, each a call of the component.
    r.listen(Duration::from_millis(800)).await;
    let seen = ticks(&r, "log.tick");
    assert!(seen.len() >= 4, "{seen:?}; stderr: {}", r.log());
    assert!(seen.windows(2).all(|w| w[1] == w[0] + 1), "{seen:?}");

    // A call while it ticks is answered as usual.
    assert_eq!(text(&r.tool("count", json!({})).await), "1");

    // Cleared: nothing comes after the answer.
    assert_eq!(
        text(&r.tool("timer_clear", json!({ "id": "log.tick" })).await),
        "cleared"
    );
    r.notifications.clear();
    assert_eq!(r.listen(Duration::from_millis(400)).await, 0);
    r.stop().await;
}

#[tokio::test]
async fn a_bad_timer_is_refused_with_why() {
    let lab = Lab::new();
    let mut r = Runner::start(&lab.config()).await;
    r.request("initialize", json!({})).await;
    let cases: [(Value, &str); 2] = [
        (json!({ "id": "a-b", "every_ms": 100 }), "timer id"),
        (json!({ "id": "fast", "every_ms": 10 }), "50 ms"),
    ];
    for (args, why) in cases {
        let refused = r.tool("timer_set", args).await;
        assert!(is_error(&refused), "{refused}");
        assert!(text(&refused).contains(why), "{refused}");
    }
    // Sixteen at most; an hour apart, so none ticks during the test.
    for n in 0..16 {
        let set = r
            .tool(
                "timer_set",
                json!({ "id": format!("t{n}"), "every_ms": 3_600_000 }),
            )
            .await;
        assert_eq!(text(&set), "set", "{set}");
    }
    let full = r
        .tool("timer_set", json!({ "id": "t16", "every_ms": 3_600_000 }))
        .await;
    assert!(text(&full).contains("16 timers"), "{full}");
    r.stop().await;
}

#[tokio::test]
async fn a_component_started_again_loses_its_timers() {
    let lab = Lab::new();
    let mut config = lab.config();
    config.limits.tool_call_ms = 500;
    let mut r = Runner::start(&config).await;
    r.request("initialize", json!({})).await;
    r.tool("timer_set", json!({ "id": "tick", "every_ms": 50 }))
        .await;
    r.listen(Duration::from_millis(300)).await;
    assert!(!ticks(&r, "tick").is_empty(), "stderr: {}", r.log());

    // A timeout starts the component again: the new instance set no timer.
    let spun = r.tool("spin", json!({})).await;
    assert_eq!(spun["error"]["data"]["reason"], "timeout", "{spun}");
    r.notifications.clear();
    assert_eq!(r.listen(Duration::from_millis(400)).await, 0);
    assert!(r.log_shows("1 timer(s) cleared").await, "{}", r.log());
    r.stop().await;
}
