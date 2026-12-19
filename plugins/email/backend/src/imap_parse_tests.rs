use super::*;
use crate::host::fake::FakeStream;

#[test]
fn a_response_is_read_whole_with_its_literals() {
    let script = "* 1 FETCH (UID 7 BODY[] {5}\r\nab\r\nc)\r\na1 OK done\r\n";
    let mut reader = Reader::new(FakeStream::new(script));
    let first = reader.response().unwrap();
    assert_eq!(first, b"* 1 FETCH (UID 7 BODY[] {5}\r\nab\r\nc)\r\n");
    assert_eq!(reader.response().unwrap(), b"a1 OK done\r\n");
    assert!(reader.response().unwrap_err().contains("closed"));
}

#[test]
fn tokens_read_lists_strings_literals_and_sections() {
    let raw = b"* 1 FETCH (UID 7 FLAGS (\\Seen) BODY[HEADER.FIELDS (FROM DATE)] {3}\r\nabc \"q\\\"x\" NIL)\r\n";
    let t = tokens(raw);
    assert_eq!(t[0], Tok::Atom("*".into()));
    assert_eq!(t[2], Tok::Atom("FETCH".into()));
    let Tok::List(items) = &t[3] else {
        panic!("{t:?}")
    };
    assert_eq!(
        items[0..2],
        [Tok::Atom("UID".into()), Tok::Atom("7".into())]
    );
    assert_eq!(items[3], Tok::List(vec![Tok::Atom("\\Seen".into())]));
    assert_eq!(
        items[4],
        Tok::Atom("BODY[HEADER.FIELDS (FROM DATE)]".into())
    );
    assert_eq!(items[5], Tok::Str(b"abc".to_vec()));
    assert_eq!(items[6].text(), "q\"x");
    assert_eq!(items[7], Tok::Nil);
    assert_eq!(
        tokens(b"* 2 FETCH (BODY[]<0> {2}\r\nhi)")[3],
        Tok::List(vec![
            Tok::Atom("BODY[]<0>".into()),
            Tok::Str(b"hi".to_vec())
        ])
    );
}

#[test]
fn literal_sizes_are_read_only_at_a_line_end() {
    assert_eq!(literal_size(b"* 1 FETCH (BODY[] {12}"), Some(12));
    assert_eq!(literal_size(b"a LOGIN {3+}"), Some(3));
    assert_eq!(literal_size(b"* OK {x}"), None);
    assert_eq!(literal_size(b"* OK {}"), None);
    assert_eq!(literal_size(b"* OK done"), None);
}

#[test]
fn arguments_are_quoted_or_sent_as_literals() {
    assert_eq!(astring("INBOX"), Part::Text("\"INBOX\"".into()));
    assert_eq!(astring("a\"b\\c"), Part::Text("\"a\\\"b\\\\c\"".into()));
    assert_eq!(
        astring("pässword"),
        Part::Literal("pässword".as_bytes().to_vec())
    );
    assert_eq!(astring("a\r\nb"), Part::Literal(b"a\r\nb".to_vec()));
}

#[test]
fn mailbox_names_decode_from_modified_utf7() {
    assert_eq!(mutf7("INBOX"), "INBOX");
    assert_eq!(mutf7("Envoy&AOk-s"), "Envoyés");
    assert_eq!(mutf7("A&-B"), "A&B");
    assert_eq!(mutf7("&ZeVnLIqe-"), "日本語");
    assert_eq!(mutf7("bad&AOk"), "bad&AOk");
}
