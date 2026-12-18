use super::*;
use crate::mcp::{Endpoint, Start};

const CREDENTIAL: &str = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";

async fn kept(input: Vec<u8>) -> String {
    let tail = Mutex::new(Vec::new());
    keep_lines(std::io::Cursor::new(input), &tail, CREDENTIAL).await;
    String::from_utf8(tail.into_inner().unwrap_or_else(|p| p.into_inner())).unwrap()
}

#[tokio::test]
async fn a_credential_across_two_pieces_is_still_removed() {
    // The piece is cut ten bytes into the credential.
    let mut input = vec![b'a'; MAX_STDERR_LINE as usize - 10];
    input.extend_from_slice(CREDENTIAL.as_bytes());
    input.extend_from_slice(b" end\n");
    let out = kept(input).await;
    assert!(
        out.ends_with("<credential> end\n"),
        "{}",
        &out[out.len() - 40..]
    );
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

#[tokio::test]
async fn a_line_over_4_mib_fails_the_segment_with_other() {
    let endpoint = Endpoint::start().await.unwrap();
    let (tx, mut rx) = mpsc::channel(crate::segment::CHANNEL);
    let route = endpoint.register("r_test", "cred".into(), Vec::new(), tx.clone());
    let mut lines = b"{\"type\":\"system\",\"subtype\":\"other\"}\n".to_vec();
    lines.extend(std::iter::repeat_n(b'x', MAX_LINE + 1));
    lines.extend_from_slice(b"\n");
    read_stdout(std::io::Cursor::new(lines), tx, route).await;
    let mut failure = None;
    while let Ok(item) = rx.try_recv() {
        match item {
            Item::Parsed(Parsed::Failed(e)) => failure = Some(e),
            Item::Eof => panic!("not read as the end of the output"),
            _ => {}
        }
    }
    let failure = failure.expect("a failure");
    assert_eq!(failure.kind, ProviderErrorKind::Other);
    assert_eq!(failure.message, LINE_TOO_LONG);
}
