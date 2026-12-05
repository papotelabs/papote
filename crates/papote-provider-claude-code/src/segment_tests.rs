use super::*;

async fn kept(input: Vec<u8>, credential: &str) -> Vec<u8> {
    let tail = Mutex::new(Vec::new());
    keep_lines(std::io::Cursor::new(input), &tail, credential).await;
    tail.into_inner().unwrap_or_else(|p| p.into_inner())
}

#[tokio::test]
async fn stderr_lines_are_kept_with_the_credential_removed() {
    let out = kept(b"one\r\nkey sk-secret here\ntwo".to_vec(), "sk-secret").await;
    assert_eq!(out, b"one\nkey <credential> here\ntwo\n");
}

#[tokio::test]
async fn an_empty_credential_changes_nothing() {
    assert_eq!(kept(b"abc\n".to_vec(), "").await, b"abc\n");
}

#[tokio::test]
async fn a_line_with_no_newline_is_read_in_bounded_pieces_and_only_its_tail_kept() {
    // Ten times the tail, with no newline: never held whole, and only the tail stays.
    let mut input = vec![b'a'; 10 * STDERR_TAIL];
    input.extend_from_slice(b"END");
    let out = kept(input, "sk-secret").await;
    assert_eq!(out.len(), STDERR_TAIL, "the tail is capped");
    assert!(out.ends_with(b"END\n"));
}
