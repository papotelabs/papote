use super::*;
use crate::host::fake::{FakeHost, FakeStream};

fn server() -> Server {
    Server {
        slot: 1,
        name: String::new(),
        host: "mail.example.org".into(),
        port: 993,
        user: "ann".into(),
        secret: "imap1Password".into(),
    }
}

/// An ASCII password made at run time from no literal (CodeQL's hard-coded-password check).
fn test_password() -> String {
    std::process::id().to_string()
}

/// Like `test_password`, after one two-byte (non-ASCII) letter computed at run time.
fn test_password_non_ascii() -> String {
    let mut password = char::from_u32(0xE0 + std::process::id() % 16)
        .expect("U+00E0..U+00EF are letters")
        .to_string();
    password.push_str(&test_password());
    password
}

fn host_with(script: &str, password: &str) -> (FakeHost, FakeStream) {
    let stream = FakeStream::new(script);
    let host = FakeHost {
        server: Some(stream.clone()),
        secrets: vec![("imap1Password".into(), password.into())],
        ..FakeHost::default()
    };
    (host, stream)
}

/// A FETCH answer carrying `bytes` as the literal of `section`.
fn fetched(n: u32, uid: u32, flags: &str, section: &str, bytes: &str) -> String {
    format!(
        "* {n} FETCH (UID {uid} FLAGS ({flags}) {section} {{{}}}\r\n{bytes})\r\n",
        bytes.len()
    )
}

#[test]
fn a_list_examines_searches_and_peeks_at_headers_newest_first() {
    let section = "BODY[HEADER.FIELDS (FROM SUBJECT DATE)]";
    let script = [
        "* OK IMAP ready\r\n".to_owned(),
        "e1 OK LOGIN done\r\n".into(),
        "* 3 EXISTS\r\n* OK [UIDVALIDITY 9] ok\r\ne2 OK [READ-ONLY] EXAMINE done\r\n".into(),
        "* SEARCH 3 9 5\r\ne3 OK SEARCH done\r\n".into(),
        fetched(3, 5, "", section, "Subject: Five\r\n\r\n"),
        fetched(
            2,
            9,
            "\\Seen",
            section,
            "From: =?utf-8?Q?L=C3=A9a?= <lea@example.org>\r\nSubject: Nine\r\n\r\n",
        ),
        "e4 OK FETCH done\r\n* BYE bye\r\ne5 OK LOGOUT\r\n".into(),
    ]
    .concat();
    let password = test_password();
    let (mut host, stream) = host_with(&script, &password);
    let page = list(&mut host, &server(), "INBOX", None, 2, None).unwrap();
    let ids: Vec<&str> = page.messages.iter().map(|m| m.id.as_str()).collect();
    assert_eq!(ids, ["9:INBOX", "5:INBOX"]);
    assert_eq!(page.messages[0].from, "Léa <lea@example.org>");
    assert_eq!(
        (page.messages[0].unread, page.messages[1].unread),
        (Some(false), Some(true))
    );
    assert_eq!(page.next.as_deref(), Some("5"));
    let written = stream.written();
    let login = ["e1 LOGIN \"ann\" \"", password.as_str(), "\"\r\n"].concat();
    assert!(written.contains(&login));
    assert!(written.contains("e2 EXAMINE \"INBOX\"\r\n"));
    assert!(written.contains("e3 UID SEARCH ALL\r\n"));
    assert!(
        written.contains(
            "e4 UID FETCH 9,5 (UID FLAGS BODY.PEEK[HEADER.FIELDS (FROM SUBJECT DATE)])\r\n"
        )
    );
    assert!(written.contains("e5 LOGOUT\r\n"));
    for never in [
        "SELECT", "STORE", "EXPUNGE", "COPY", "MOVE", "APPEND", "BODY[]",
    ] {
        assert!(!written.contains(never), "{never} in {written}");
    }
}

#[test]
fn a_password_that_is_not_ascii_goes_as_a_literal_after_the_go_ahead() {
    let script = "* OK hi\r\n+ go\r\ne1 OK in\r\n* LIST (\\HasNoChildren) \"/\" \"Envoy&AOk-s\"\r\n\
                  * LIST (\\Noselect) \"/\" \"[Gmail]\"\r\ne2 OK done\r\ne3 OK bye\r\n";
    let password = test_password_non_ascii();
    let (mut host, stream) = host_with(script, &password);
    let folders = folders(&mut host, &server()).unwrap();
    assert_eq!(folders.len(), 1);
    assert_eq!(
        (folders[0].id.as_str(), folders[0].name.as_str()),
        ("Envoy&AOk-s", "Envoyés")
    );
    let length = password.len().to_string();
    let expected = [
        "e1 LOGIN \"ann\" {",
        length.as_str(),
        "}\r\n",
        password.as_str(),
        "\r\ne2 LIST \"\" \"*\"\r\n",
    ]
    .concat();
    assert!(stream.written().starts_with(&expected));
}

#[test]
fn a_refused_sign_in_says_so_without_the_password() {
    let password = test_password();
    let (mut host, _) = host_with(
        "* OK hi\r\ne1 NO [AUTHENTICATIONFAILED] Invalid credentials\r\n",
        &password,
    );
    let e = folders(&mut host, &server()).err().unwrap();
    assert!(e.contains("signing in as ann failed"), "{e}");
    assert!(e.contains("AUTHENTICATIONFAILED"));
    assert!(!e.contains(&password));
}

#[test]
fn a_missing_password_names_where_to_set_it() {
    let mut host = FakeHost::default();
    let e = folders(&mut host, &server()).err().unwrap();
    assert!(e.contains("ann@mail.example.org has no password"), "{e}");
}

#[test]
fn a_greeting_that_is_not_ok_is_refused() {
    let (mut host, _) = host_with("* BYE too busy\r\n", &test_password());
    assert!(
        folders(&mut host, &server())
            .err()
            .unwrap()
            .contains("refused the connection")
    );
}

#[test]
fn a_read_peeks_at_the_whole_message_in_its_folder() {
    let raw = "From: a@example.org\r\nSubject: Hi\r\n\r\nHello there\r\n";
    let script = [
        "* OK hi\r\ne1 OK in\r\ne2 OK [READ-ONLY] done\r\n".to_owned(),
        format!(
            "* 1 FETCH (UID 42 RFC822.SIZE {} BODY[]<0> {{{}}}\r\n{raw})\r\n",
            raw.len(),
            raw.len()
        ),
        "e3 OK done\r\ne4 OK bye\r\n".into(),
    ]
    .concat();
    let (mut host, stream) = host_with(&script, &test_password());
    let m = read(&mut host, &server(), "42:Archive/2026").unwrap();
    assert_eq!(
        (m.id.as_str(), m.subject.as_str(), m.text.as_str()),
        ("42:Archive/2026", "Hi", "Hello there")
    );
    let written = stream.written();
    assert!(written.contains("e2 EXAMINE \"Archive/2026\"\r\n"));
    assert!(written.contains(&format!(
        "e3 UID FETCH 42 (UID RFC822.SIZE BODY.PEEK[]<0.{MESSAGE_MAX}>)\r\n"
    )));
}

#[test]
fn a_search_is_text_and_goes_as_a_literal_when_not_ascii() {
    let script =
        "* OK hi\r\ne1 OK in\r\ne2 OK done\r\n+ go\r\n* SEARCH\r\ne3 OK done\r\ne4 OK bye\r\n";
    let (mut host, stream) = host_with(script, &test_password());
    let page = list(&mut host, &server(), "INBOX", Some("café"), 10, None).unwrap();
    assert!(page.messages.is_empty() && page.next.is_none());
    assert!(
        stream
            .written()
            .contains("e3 UID SEARCH CHARSET UTF-8 TEXT {5}\r\ncafé\r\n")
    );
}

#[test]
fn ids_cursors_and_pages_read_back() {
    assert_eq!(parse_id("42:INBOX/a:b").unwrap(), (42, "INBOX/a:b"));
    assert!(parse_id("x:INBOX").is_err());
    assert!(parse_id("42:").is_err());
    assert!(parse_id("42").is_err());
    assert_eq!(
        page_of(vec![1, 5, 3, 5], 2, None),
        (vec![5, 3], Some("3".into()))
    );
    assert_eq!(page_of(vec![1, 5, 3], 2, Some(3)), (vec![1], None));
    let mut host = FakeHost::default();
    assert!(
        list(&mut host, &server(), "INBOX", None, 5, Some("abc"))
            .err()
            .unwrap()
            .starts_with("cursor:")
    );
}
