use super::super::{BROWSER_LAYOUT, BrowserFailure, BrowserRequest};
use super::*;
use serde_json::json;

fn parse(params: Value) -> Result<BrowserRequest, BrowserFailure> {
    BrowserRequest::parse(BROWSER_LAYOUT, &params)
}

#[test]
fn a_layout_check_takes_a_part_or_the_whole_page() {
    let Ok(BrowserRequest::Layout(layout)) = parse(json!({ "selector": "main" })) else {
        panic!("not a layout check")
    };
    assert_eq!(layout.selector.as_deref(), Some("main"));
    let request = parse(json!({ "v": 1 })).expect("parses");
    assert_eq!(request.method(), BROWSER_LAYOUT);
    assert_eq!(request, BrowserRequest::Layout(LayoutParams::default()));
}

#[test]
fn a_layout_check_refuses_what_it_does_not_know() {
    for params in [
        json!({ "selector": "" }),
        json!({ "tags": ["wcag2a"] }),
        json!({ "owner": "person" }),
        json!({ "v": 2 }),
    ] {
        assert!(
            matches!(parse(params.clone()), Err(BrowserFailure::Invalid(_))),
            "{params}"
        );
    }
}

#[test]
fn the_kinds_are_listed_worst_first_each_with_its_words() {
    assert_eq!(layout_rank("page-overflow"), 0);
    assert!(layout_rank("clipped-text") < layout_rank("overlap"));
    assert!(layout_rank("misaligned") < layout_rank("truncated"));
    assert_eq!(layout_rank("truncated"), LAYOUT_KINDS.len() - 1);
    assert_eq!(layout_rank("made-up"), LAYOUT_KINDS.len());
    assert!(layout_help("overlap").is_some_and(|h| h.contains("overlap")));
    assert_eq!(layout_help("made-up"), None);
}

#[test]
fn an_answer_reads_back_as_the_script_gives_it() {
    let answer: LayoutDefect = serde_json::from_value(json!({
        "kind": "overlap", "count": 2,
        "examples": [{ "target": "#a", "summary": "s", "x": -3, "y": 4, "width": 5, "height": 6 }],
    }))
    .expect("a defect without its help");
    assert_eq!(answer.help, "");
    assert_eq!(answer.examples[0].x, -3);
}
