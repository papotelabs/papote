use super::*;
use crate::fake::FakeParser;

#[test]
fn a_line_is_an_item_and_a_tool_call_line_announces_its_call() {
    let mut stream = Stream(FakeParser);
    let (item, call) = stream.line("hello").unwrap();
    assert!(matches!(item, Item::Line(text) if text == "hello"));
    assert!(call.is_none());

    let (item, call) = stream.line("call c1").unwrap();
    assert!(matches!(item, Item::Line(_)));
    let call = call.unwrap();
    assert_eq!(
        (call.id.as_str(), call.name.as_str()),
        ("c1", "files__read")
    );
}

#[test]
fn a_line_the_parser_skips_is_skipped_and_the_limits_have_their_items() {
    let mut stream = Stream(FakeParser);
    assert!(stream.line("  ").is_none());
    assert!(matches!(stream.too_long(), Item::TooLong));
    assert!(matches!(stream.eof(), Item::Eof));
}
