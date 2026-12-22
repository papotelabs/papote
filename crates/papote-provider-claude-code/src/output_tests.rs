use super::*;
use crate::mcp::{Endpoint, Start};
use papote_provider_cli_common::output::MAX_LINE;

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
