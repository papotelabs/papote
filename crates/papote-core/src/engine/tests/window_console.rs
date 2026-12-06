//! `papote.window_console`: offered always (not only in the dev loop), read-only, and its
//! answer marks what the window said as untrusted.

use super::confirm_notify::result_of;
use super::{World, world};
use crate::plugin::browser::{UNTRUSTED_CLOSE, UNTRUSTED_OPEN};
use crate::time::Timestamp;
use crate::window_console::{ConsoleEntry, ConsoleLevel, ConsoleSource, WindowConsole};
use crate::window_console_tool::NOTHING_RECEIVED;
use serde_json::json;
use std::sync::Arc;

fn offered(w: &World) -> bool {
    let requests = w.provider.requests();
    let last = requests.last().expect("a model call");
    last.tools
        .iter()
        .any(|t| t.name == "papote__window_console")
}

#[test]
fn it_is_offered_outside_the_dev_loop_and_says_when_nothing_was_received() {
    let w = world();
    w.provider
        .push_tool_call("toolu_1", "papote__window_console", json!({}));
    w.provider.push_text("Done.");
    w.send("Read the console.");
    assert!(offered(&w));
    assert_eq!(result_of(&w, "toolu_1"), (NOTHING_RECEIVED.into(), false));
    assert!(w.cards().is_empty(), "read-only: no card");
}

#[test]
fn it_reads_what_the_window_reported_between_untrusted_markers() {
    let mut w = world();
    let console = Arc::new(WindowConsole::new(w.clock.clone()));
    console.report(
        "page1",
        vec![ConsoleEntry {
            time: Timestamp(1_800_000_000_000),
            level: ConsoleLevel::Error,
            source: ConsoleSource::Error,
            text: "TypeError: x is undefined".into(),
            stack: Some("at tab.ts:1:2".into()),
        }],
    );
    w.engine = w.restarted().with_window_console(console);
    w.provider.push_tool_call(
        "toolu_1",
        "papote__window_console",
        json!({ "level": "error", "grep": "typeerror" }),
    );
    w.provider
        .push_tool_call("toolu_2", "papote__window_console", json!({ "limit": 0 }));
    w.provider.push_text("Done.");
    w.send("Read the console.");
    let (content, is_error) = result_of(&w, "toolu_1");
    assert!(!is_error, "{content}");
    assert!(content.contains(UNTRUSTED_OPEN) && content.contains(UNTRUSTED_CLOSE));
    assert!(content.contains("window page1"), "{content}");
    assert!(
        content.contains("error error TypeError: x is undefined\n    at tab.ts:1:2"),
        "{content}"
    );
    let (content, is_error) = result_of(&w, "toolu_2");
    assert!(is_error && content.contains("limit"), "{content}");
}
