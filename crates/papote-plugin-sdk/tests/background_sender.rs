//! A native backend's sender for its background activities (`background::set_sender`). A test
//! binary of its own, with this one test: the sender is the process's, set once, and would
//! take the lines of every other test that reads `take_sent`.

use papote_plugin_sdk::background::{self, BackgroundActivity, BackgroundBegin};
use serde_json::Value;
use std::sync::Mutex;

/// What the sender was given, in order.
static WRITTEN: Mutex<Vec<String>> = Mutex::new(Vec::new());

#[test]
fn once_set_the_sender_takes_every_threads_changes_and_nothing_is_queued() {
    // No sender yet: queued on the thread, as a component's native tests read them.
    drop(BackgroundActivity::begin("Queued"));
    assert_eq!(background::take_sent().len(), 2);

    assert!(background::set_sender(|line| {
        WRITTEN.lock().unwrap().push(line);
    }));
    assert!(!background::set_sender(|_| {}), "the first sender stays");
    assert!(!background::send_on_stdout(), "the first sender stays");

    // From another thread (a backend's own worker), and from this one.
    std::thread::spawn(|| {
        let walk = BackgroundBegin::new("Measuring").key("walk").start();
        walk.set_progress(0.5);
        walk.clear_progress();
    })
    .join()
    .unwrap();
    BackgroundBegin::new("Fetching").key("fetch").start().end();

    let written: Vec<Value> = std::mem::take(&mut *WRITTEN.lock().unwrap())
        .iter()
        .map(|line| {
            assert!(!line.contains('\n'), "one line each: {line:?}");
            serde_json::from_str(line).unwrap()
        })
        .collect();
    let said: Vec<(&str, &str)> = written
        .iter()
        .map(|m| {
            (
                m["method"].as_str().unwrap(),
                m["params"]["id"].as_str().unwrap(),
            )
        })
        .collect();
    assert_eq!(
        said,
        [
            ("background.begin", "walk"),
            ("background.update", "walk"),
            ("background.update", "walk"),
            ("background.end", "walk"),
            ("background.begin", "fetch"),
            ("background.end", "fetch"),
        ]
    );
    assert_eq!(written[2]["params"]["progress"], Value::Null);
    assert!(background::take_sent().is_empty(), "sent, not queued");
}
