//! A plugin tool call that succeeded although the sandbox refused it something: the plugin
//! dealt with the refusal itself, so its result stands (text, images, not `isError`), with the
//! refusal's line after it and the `permission-refused` card shown, so the person can still
//! allow it. A call that failed keeps the refusal as its result ([`super::refused`]).

use super::refused::{failed, fetched, refusal_cards, refused, refusing_world, results};
use crate::attachment::fixtures::png;
use crate::card::{CardBody, CardStatus};
use crate::conversation::TurnStatus;
use crate::message::Block;
use crate::plugin::activity::ActivityInterface;
use crate::plugin::mcp::ReturnedImage;
use serde_json::json;

/// What the model is told of a refused `https://h.org`.
const HOST_REFUSED: &str = "refused by the sandbox: network https://h.org. The person has been \
                            asked; retry only if you are told it is allowed.";

#[test]
fn a_refusal_during_a_call_that_succeeded_keeps_its_result_with_the_line_and_the_card() {
    let w = refusing_world();
    w.plugins.report_next(vec![refused(
        &w,
        ActivityInterface::Http,
        "https://h.org:443/a",
    )]);
    w.plugins.push(Ok(fetched()));
    // The same host again in the turn: the line again, no second card.
    w.plugins.report_next(vec![refused(
        &w,
        ActivityInterface::Http,
        "https://h.org:443/b",
    )]);
    w.plugins.push(Ok(fetched()));
    w.provider
        .push_tool_call("toolu_1", "demo__fetch", json!({}));
    w.provider
        .push_tool_call("toolu_2", "demo__fetch", json!({}));
    w.provider.push_text("Fetched what I could.");
    let run = w.send("Fetch it.");

    assert_eq!(w.turn(&run).status, TurnStatus::Completed, "no wait");
    let kept = (format!("Fetched.\n{HOST_REFUSED}"), false);
    assert_eq!(results(&w), [kept.clone(), kept]);
    let cards = refusal_cards(&w);
    assert_eq!(cards.len(), 1, "{cards:?}");
    let CardBody::PermissionRefused(data) = &cards[0].body else {
        unreachable!()
    };
    assert_eq!(data.refusal.target, "https://h.org");
    assert_eq!(data.tool.as_deref(), Some("demo.fetch"));
    assert!(data.allow_once);
    assert_eq!(cards[0].status, Some(CardStatus::Pending));
    assert_eq!(
        cards[0].tool_call_id.as_ref().map(|c| c.0.as_str()),
        Some("toolu_1")
    );
}

#[test]
fn each_refusal_of_a_call_that_succeeded_is_a_line_after_its_result() {
    let w = refusing_world();
    w.plugins.report_next(vec![
        refused(&w, ActivityInterface::Http, "https://h.org:443/a"),
        refused(&w, ActivityInterface::Process, "docker"),
    ]);
    w.plugins.push(Ok(fetched()));
    w.provider
        .push_tool_call("toolu_1", "demo__fetch", json!({}));
    w.provider.push_text("Done.");
    w.send("Fetch it.");

    let results = results(&w);
    let lines: Vec<&str> = results[0].0.lines().collect();
    assert_eq!(lines.len(), 3, "{results:?}");
    assert_eq!((lines[0], lines[1]), ("Fetched.", HOST_REFUSED));
    assert!(lines[2].contains("program docker"), "{results:?}");
    assert!(!results[0].1, "not an error");
    assert_eq!(refusal_cards(&w).len(), 2);
}

#[test]
fn a_call_that_succeeded_keeps_its_images_when_something_was_refused() {
    let w = refusing_world();
    w.plugins.report_next(vec![refused(
        &w,
        ActivityInterface::Http,
        "https://h.org:443/a",
    )]);
    let mut outcome = fetched();
    outcome.images = vec![ReturnedImage {
        bytes: png(64, 48),
        path: None,
    }];
    w.plugins.push(Ok(outcome));
    w.provider
        .push_tool_call("toolu_1", "demo__fetch", json!({}));
    w.provider.push_text("Done.");
    w.send("Fetch it.");

    let kept: Vec<usize> = w
        .messages()
        .iter()
        .flat_map(|m| m.blocks.iter())
        .filter_map(|b| match b {
            Block::ToolResult { images, .. } => Some(images.len()),
            _ => None,
        })
        .collect();
    assert_eq!(kept, [1], "the image is kept with the result");
    assert_eq!(results(&w), [(format!("Fetched.\n{HOST_REFUSED}"), false)]);
    assert_eq!(refusal_cards(&w).len(), 1);
}

/// The old rule still holds for a call that failed: in the same turn as one that succeeded,
/// its result is the refusal alone, as an error.
#[test]
fn a_call_that_failed_still_has_the_refusal_as_its_result() {
    let w = refusing_world();
    w.plugins.report_next(vec![refused(
        &w,
        ActivityInterface::Http,
        "https://h.org:443/a",
    )]);
    w.plugins.push(Ok(fetched()));
    w.plugins
        .report_next(vec![refused(&w, ActivityInterface::Process, "docker")]);
    w.plugins.push(Ok(failed()));
    w.provider
        .push_tool_call("toolu_1", "demo__fetch", json!({}));
    w.provider
        .push_tool_call("toolu_2", "demo__fetch", json!({}));
    w.provider.push_text("Partly.");
    w.send("Fetch it.");

    let results = results(&w);
    assert_eq!(results[0], (format!("Fetched.\n{HOST_REFUSED}"), false));
    assert!(results[1].1, "{results:?}");
    assert!(
        results[1]
            .0
            .starts_with("refused by the sandbox: program docker"),
        "{results:?}"
    );
    assert_eq!(refusal_cards(&w).len(), 2);
}
