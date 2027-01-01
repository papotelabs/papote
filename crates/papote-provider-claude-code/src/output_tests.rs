use super::*;
use crate::kept::{Keeper, Offer, planned};
use crate::mcp::{Endpoint, Extras, Start};
use papote_core::ids::{ConversationId, RunId};
use papote_core::outside::{SegmentRequest, SessionStart};
use papote_core::provider::ToolSpec;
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

const SESSION: &str = "0b9f4c7e-3d5a-4c1e-9a52-6a8f1d2e7b30";
const INIT: &str = r#"{"type":"system","subtype":"init","session_id":"s","model":"m","tools":["ToolSearch","mcp__papote__files__read"],"mcp_servers":[{"name":"papote","status":"connected"}]}"#;
const STEP: &str = r#"{"type":"stream_event","event":{"type":"message_start"}}"#;
const COMPACT: &str =
    r#"{"type":"system","subtype":"compact_boundary","compact_metadata":{"trigger":"auto"}}"#;

/// Reads the `lines` of a segment of the session whose route holds `keeper`: whether its file
/// exists after.
async fn file_after(lines: &[&str], file_of: &std::path::Path, keeper: Keeper) -> bool {
    let endpoint = Endpoint::start().await.unwrap();
    let (tx, mut rx) = mpsc::channel(crate::segment::CHANNEL);
    let offer = Offer {
        search: true,
        deferred: Default::default(),
        keeper,
    };
    let extras = Extras::of(offer);
    let route = endpoint.register_with("r_test", "cred".into(), Vec::new(), tx.clone(), extras);
    let text = lines.join("\n") + "\n";
    read_stdout(std::io::Cursor::new(text), tx, route).await;
    // Every line came through, in order, whatever was done with the file.
    let mut seen = Vec::new();
    while let Ok(item) = rx.try_recv() {
        seen.push(item);
    }
    assert!(matches!(seen.last(), Some(Item::Eof)));
    file_of.exists()
}

/// What the route of a segment with a tool, of the session, in `tmp`, would hold to keep it.
async fn keeper_in(tmp: &std::path::Path, session: SessionStart) -> Keeper {
    keeper_for(tmp, session, false).await
}

/// [`keeper_in`] for a segment that is `secret` or not.
async fn keeper_for(tmp: &std::path::Path, session: SessionStart, secret: bool) -> Keeper {
    let ids = papote_core::fakes::CountingIds::default();
    let request = SegmentRequest {
        run: RunId::generate(&ids),
        conversation: ConversationId::generate(&ids),
        agent: "assistant".into(),
        model: "default".into(),
        effort: None,
        system: "Be brief.".into(),
        prompt: "hi".into(),
        images: Vec::new(),
        session,
        working_folder: None,
        tools: vec![ToolSpec {
            name: "files__read".into(),
            description: "Reads.".into(),
            input_schema: serde_json::json!({"type": "object"}),
        }],
        budget_micros: None,
        limits: Default::default(),
        slot_wait: Default::default(),
        secret,
    };
    planned(tmp, request).await.1.keeper
}

#[tokio::test]
async fn a_secret_segment_writes_no_session_file() {
    let tmp = tempfile::tempdir().expect("a folder");
    let path = crate::kept::file(tmp.path(), SESSION).expect("a plain id");
    let keeper = keeper_for(tmp.path(), SessionStart::New(SESSION.into()), true).await;
    assert!(!file_after(&[INIT, STEP], &path, keeper).await);
    let left = std::fs::read_dir(tmp.path()).expect("the folder").count();
    assert_eq!(left, 0, "nothing at all was written");
}

#[tokio::test]
async fn the_sessions_file_is_written_at_the_first_step_and_forgotten_at_a_compaction() {
    let tmp = tempfile::tempdir().expect("a folder");
    let path = crate::kept::file(tmp.path(), SESSION).expect("a plain id");
    let new = || SessionStart::New(SESSION.into());

    // A segment that never reached the model (no step) writes nothing.
    let keeper = keeper_in(tmp.path(), new()).await;
    assert!(!file_after(&[INIT], &path, keeper).await);

    // One that did, writes it.
    let keeper = keeper_in(tmp.path(), new()).await;
    assert!(file_after(&[INIT, STEP], &path, keeper).await);

    // `claude` compacted the session itself during a segment: forgotten, and what this segment
    // would have written after is not written.
    let keeper = keeper_in(tmp.path(), SessionStart::Resume(SESSION.into())).await;
    assert!(!file_after(&[INIT, COMPACT, STEP], &path, keeper).await);
}
