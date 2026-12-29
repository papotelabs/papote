use super::*;
use serde_json::{Value, json};
use std::sync::Arc;

const CREDENTIAL: &str = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";

async fn kept(input: Vec<u8>) -> String {
    let tail = Mutex::new(Vec::new());
    keep_lines("test", std::io::Cursor::new(input), &tail, CREDENTIAL).await;
    String::from_utf8(tail.into_inner().unwrap_or_else(|p| p.into_inner())).unwrap()
}

#[tokio::test]
async fn a_credential_across_two_pieces_is_still_removed() {
    // The piece is cut ten bytes into the credential.
    let mut input = vec![b'a'; MAX_STDERR_LINE as usize - 10];
    input.extend_from_slice(CREDENTIAL.as_bytes());
    input.extend_from_slice(b" end\n");
    let out = kept(input).await;
    assert!(out.ends_with("<credential> end\n"));
    assert!(!out.contains(&CREDENTIAL[..10]));
    assert!(!out.contains(&CREDENTIAL[10..]));
}

#[tokio::test]
async fn a_start_of_the_credential_left_at_the_end_is_not_logged() {
    let mut input = vec![b'a'; MAX_STDERR_LINE as usize - 10];
    input.extend_from_slice(&CREDENTIAL.as_bytes()[..20]);
    let out = kept(input).await;
    assert!(!out.contains(&CREDENTIAL[..10]));
    assert!(out.ends_with("aaa\n"));
}

#[tokio::test]
async fn a_credential_split_across_two_reads_of_a_pipe_is_still_removed() {
    // A pipe hands the bytes over in pieces of its own: the credential straddles two reads.
    let (mut writer, reader) = tokio::io::duplex(16);
    let tail = Arc::new(Mutex::new(Vec::new()));
    let reading = {
        let tail = tail.clone();
        tokio::spawn(async move { keep_lines("test", reader, &tail, CREDENTIAL).await })
    };
    let bytes = format!("before {CREDENTIAL} after\n");
    for piece in bytes.as_bytes().chunks(7) {
        writer.write_all(piece).await.unwrap();
    }
    drop(writer);
    reading.await.unwrap();
    let out = String::from_utf8(tail.lock().unwrap().clone()).unwrap();
    assert_eq!(out, "before <credential> after\n");
}

#[tokio::test]
async fn an_empty_credential_removes_nothing() {
    let tail = Mutex::new(Vec::new());
    keep_lines(
        "test",
        std::io::Cursor::new(b"hello\r\n".to_vec()),
        &tail,
        "",
    )
    .await;
    assert_eq!(*tail.lock().unwrap(), b"hello\n");
}

#[test]
fn only_a_possible_start_of_the_credential_is_held_back() {
    let c = b"secret";
    assert_eq!(held_back(b"xx sec", c), 3);
    assert_eq!(
        held_back(b"xx secret", c),
        0,
        "a whole one is replaced, not held"
    );
    assert_eq!(held_back(b"xx secrets", c), 1, "an `s` may start the next");
    assert_eq!(held_back(b"xx", c), 0);
    assert_eq!(held_back(b"s", b""), 0);
}

/// Lines that are tool calls (`call <id> <tool>`) or skipped (`skip`).
struct Test;

impl Lines for Test {
    type Item = String;

    fn line(&mut self, text: &str) -> Option<(String, Option<Announced>)> {
        let mut words = text.split(' ');
        match (words.next(), words.next(), words.next()) {
            (Some("call"), Some(id), Some(tool)) => Some((
                text.to_owned(),
                Some(Announced {
                    id: id.to_owned(),
                    name: tool.to_owned(),
                    input: json!({}),
                }),
            )),
            (Some("skip"), ..) => None,
            _ => Some((text.to_owned(), None)),
        }
    }

    fn too_long(&self) -> String {
        "too long".into()
    }

    fn eof(&self) -> String {
        "eof".into()
    }
}

#[tokio::test]
async fn stdout_is_read_by_line_and_a_call_is_announced_once_its_item_is_queued() {
    let (tx, mut rx) = mpsc::channel(8);
    let seen = Seen::default();
    let input = b"hello\r\nskip me\ncall c1 files__read\nlast".to_vec();
    read_stdout(std::io::Cursor::new(input), tx, &seen, Test).await;
    let mut items = Vec::new();
    while let Ok(item) = rx.try_recv() {
        items.push(item);
    }
    assert_eq!(
        items,
        ["hello", "call c1 files__read", "last", "eof"],
        "a line without its end, the last one without a newline, then the end"
    );
    assert_eq!(
        seen.take("files__read", &Value::Null).as_deref(),
        Some("c1")
    );
}

#[tokio::test]
async fn a_line_over_the_limit_ends_the_segment_and_is_no_end_of_output() {
    let (tx, mut rx) = mpsc::channel(8);
    let mut input = b"first\n".to_vec();
    input.extend(std::iter::repeat_n(b'x', MAX_LINE + 1));
    input.push(b'\n');
    read_stdout(std::io::Cursor::new(input), tx, &Seen::default(), Test).await;
    let mut items = Vec::new();
    while let Ok(item) = rx.try_recv() {
        items.push(item);
    }
    assert_eq!(items, ["first", "too long"]);
}

#[tokio::test]
async fn the_prompt_is_written_and_stdin_closed() {
    let (writer, mut reader) = tokio::io::duplex(64);
    write_prompt(writer, "the prompt".into()).await;
    let mut got = String::new();
    reader.read_to_string(&mut got).await.unwrap();
    assert_eq!(got, "the prompt");
}
