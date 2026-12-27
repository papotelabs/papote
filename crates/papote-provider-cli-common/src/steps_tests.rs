use super::*;
use crate::fake::FakeSteps;

fn names(outs: &[Out]) -> Vec<&'static str> {
    outs.iter()
        .map(|o| match o {
            Out::Event(SegmentEvent::StepStarted) => "start",
            Out::Event(SegmentEvent::StepEnded) => "end",
            Out::Event(SegmentEvent::ToolResult { .. }) => "result",
            Out::Event(SegmentEvent::Model(_)) => "model",
            _ => "other",
        })
        .collect()
}

#[test]
fn a_step_opens_once_and_closes_once() {
    let mut tracker = Tracker::default();
    let mut out = Vec::new();
    tracker.close_step(&mut out);
    tracker.open_step(&mut out);
    tracker.open_step(&mut out);
    tracker.close_step(&mut out);
    tracker.close_step(&mut out);
    assert_eq!(names(&out), ["start", "end"]);
}

#[test]
fn a_call_that_reaches_papote_ends_its_step_and_its_cli_result_is_not_passed_on() {
    let mut steps = FakeSteps::default();
    assert_eq!(names(&steps.on_parsed("text".into())), ["start", "model"]);
    let ended = steps.before_request(&ToolCallId("c1".into()));
    assert_eq!(names(&ended), ["end"]);

    let mut out = Vec::new();
    steps
        .tracker
        .tool_result("c1".into(), "done".into(), false, &mut out);
    assert!(out.is_empty(), "Papote ran c1: {out:?}");
    steps
        .tracker
        .tool_result("c2".into(), "ran by the CLI".into(), true, &mut out);
    let [
        Out::Event(SegmentEvent::ToolResult {
            call_id,
            content,
            is_error,
        }),
    ] = &out[..]
    else {
        panic!("one result: {out:?}");
    };
    assert_eq!(
        (call_id.0.as_str(), content.as_str(), *is_error),
        ("c2", "ran by the CLI", true)
    );
}

#[test]
fn a_tool_result_ends_the_open_step_first() {
    let mut tracker = Tracker::default();
    let mut out = Vec::new();
    tracker.open_step(&mut out);
    tracker.tool_result("c".into(), String::new(), false, &mut out);
    assert_eq!(names(&out), ["start", "end", "result"]);
}
