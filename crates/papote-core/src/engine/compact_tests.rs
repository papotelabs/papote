use super::*;
use crate::choice::ApprovalMode;
use crate::time::Timestamp;

/// A valid id of kind `prefix` (`m`, `r`, `c`) numbered `n` (0 to 9).
fn ulid(prefix: &str, n: u8) -> String {
    format!("{prefix}_01ARZ3NDEKTSV4RRFFQ69G5FA{n}")
}

fn mid(n: u8) -> MessageId {
    MessageId::parse(&ulid("m", n)).unwrap()
}

fn conv(compactions: Vec<Compaction>) -> Conversation {
    Conversation {
        id: ConversationId::parse(&ulid("c", 1)).unwrap(),
        workspace: None,
        title: String::new(),
        tags: Vec::new(),
        meta: Vec::new(),
        state: ConversationState::YourTurn,
        agent: "assistant".into(),
        provider: "anthropic".into(),
        model: "m".into(),
        effort: None,
        approval_mode: ApprovalMode::default(),
        model_chosen: false,
        effort_chosen: false,
        cost_micros: 0,
        message_count: 0,
        outside_session: None,
        next_message: None,
        compactions,
        context_tokens: None,
        context_window: None,
        learning_from: Vec::new(),
        tool_changes: Vec::new(),
        own_working_folder: false,
        working_folder: None,
        proposed_by: None,
        prepared_by: None,
        preset_title: None,
        tool_bound: Vec::new(),
        automation: None,
        secret: false,
        waiting_for_place_since: None,
        created_at: Timestamp(1),
        updated_at: Timestamp(1),
    }
}

fn msg(id: u8, turn: u8, role: Role, text: &str) -> Message {
    Message {
        id: mid(id),
        conversation_id: ConversationId::parse(&ulid("c", 1)).unwrap(),
        turn_id: RunId::parse(&ulid("r", turn)).unwrap(),
        role,
        status: MessageStatus::Complete,
        created_at: Timestamp(1),
        blocks: vec![Block::Text { text: text.into() }],
        prompt_sources: None,
        agent: None,
    }
}

fn compaction(up_to: u8, by: CompactedBy, summary: Option<&str>) -> Compaction {
    Compaction {
        up_to: mid(up_to),
        by,
        summary: summary.map(str::to_owned),
        model: "anthropic/m".into(),
        tokens_before: None,
        cost_micros: 0,
        at: Timestamp(2),
    }
}

fn history() -> Vec<Message> {
    vec![
        msg(1, 1, Role::User, "first"),
        msg(2, 1, Role::Assistant, "one"),
        msg(3, 2, Role::User, "second"),
        msg(4, 2, Role::Assistant, "two"),
    ]
}

fn texts(view: &[Message]) -> Vec<String> {
    view.iter()
        .flat_map(|m| &m.blocks)
        .filter_map(|b| match b {
            Block::Text { text } => Some(text.clone()),
            _ => None,
        })
        .collect()
}

#[test]
fn without_a_compaction_the_view_is_the_whole_history() {
    assert_eq!(compacted_view(&history(), &conv(Vec::new())), history());
}

#[test]
fn a_summary_stands_for_the_messages_it_covers() {
    let c = conv(vec![compaction(2, CompactedBy::Papote, Some("S1"))]);
    let view = compacted_view(&history(), &c);
    let t = texts(&view);
    assert_eq!(t.len(), 3);
    assert!(t[0].starts_with(SUMMARY_HEAD) && t[0].ends_with("S1"));
    assert_eq!(&t[1..], ["second", "two"]);
    assert_eq!(view[0].role, Role::User);
}

#[test]
fn the_latest_summary_wins_and_a_provider_compaction_does_not_hide_it() {
    let c = conv(vec![
        compaction(2, CompactedBy::Papote, Some("S1")),
        compaction(3, CompactedBy::Papote, Some("S2")),
        compaction(4, CompactedBy::Provider, None),
    ]);
    let t = texts(&compacted_view(&history(), &c));
    assert!(t[0].ends_with("S2"));
    assert_eq!(&t[1..], ["two"]);
}

#[test]
fn a_summary_whose_message_is_gone_is_ignored() {
    let c = conv(vec![compaction(9, CompactedBy::Papote, Some("S"))]);
    assert_eq!(compacted_view(&history(), &c), history());
}

#[test]
fn the_last_complete_message_ends_a_compaction() {
    let mut h = history();
    let mut streaming = msg(5, 3, Role::Assistant, "partial");
    streaming.status = MessageStatus::Streaming;
    h.push(streaming);
    assert_eq!(last_complete(&h), Some(mid(4)));
    assert_eq!(last_complete(&[]), None);
}

fn with_blocks(id: u8, blocks: Vec<Block>) -> Message {
    let mut m = msg(id, 1, Role::Assistant, "");
    m.blocks = blocks;
    m
}

#[test]
fn a_message_without_blocks_or_still_streaming_does_not_end_a_compaction() {
    let mut empty = msg(5, 3, Role::Assistant, "");
    empty.blocks.clear();
    let mut h = history();
    h.push(empty);
    assert_eq!(last_complete(&h), Some(mid(4)));

    let mut streaming = msg(1, 1, Role::User, "only");
    streaming.status = MessageStatus::Streaming;
    assert_eq!(last_complete(&[streaming]), None);
    assert_eq!(last_complete(&history()[..1]), Some(mid(1)));
}

#[test]
fn tokens_are_estimated_at_four_characters_each_rounded_down() {
    let text = |s: &str| vec![msg(1, 1, Role::User, s)];
    assert_eq!(estimate_tokens(&[]), 0);
    assert_eq!(estimate_tokens(&text("abc")), 0);
    assert_eq!(estimate_tokens(&text("abcd")), 1);
    assert_eq!(estimate_tokens(&text("abcdefg")), 1);
    assert_eq!(estimate_tokens(&text("abcdefgh")), 2);
    // Summed over messages before dividing: two of three make six, one token.
    assert_eq!(
        estimate_tokens(&[msg(1, 1, Role::User, "abc"), msg(2, 1, Role::User, "def")]),
        1
    );
}

#[test]
fn tool_calls_and_results_count_and_other_blocks_do_not() {
    let call = Block::ToolCall {
        id: crate::ids::ToolCallId("t1".into()),
        name: "papote.read".into(),
        // `{"a":1}`: seven characters.
        input: serde_json::json!({ "a": 1 }),
        started_at: None,
    };
    let result = Block::ToolResult {
        tool_call_id: crate::ids::ToolCallId("t1".into()),
        content: "x".repeat(9),
        is_error: false,
        command: None,
        failure: None,
        images: Vec::new(),
    };
    let thinking = Block::Thinking {
        text: "y".repeat(400),
        signature: None,
    };
    let m = with_blocks(1, vec![call, result, thinking]);
    assert_eq!(estimate_tokens(&[m]), 4);
}

#[test]
fn multibyte_text_is_measured_in_bytes() {
    // "日本" is two characters of three bytes each: six bytes, one token. The estimate is
    // rough and counts bytes, not characters (see the report).
    assert_eq!(estimate_tokens(&[msg(1, 1, Role::User, "日本")]), 1);
}

#[test]
fn a_summary_up_to_the_last_message_is_the_whole_view() {
    let c = conv(vec![compaction(4, CompactedBy::Papote, Some("S"))]);
    let view = compacted_view(&history(), &c);
    assert_eq!(view.len(), 1);
    // It stands for the message it ends at: that message's id and turn, the compaction's time.
    assert_eq!(view[0].id, mid(4));
    assert_eq!(view[0].turn_id, history()[3].turn_id);
    assert_eq!(view[0].created_at, Timestamp(2));
    assert_eq!(view[0].status, MessageStatus::Complete);
    assert_eq!(texts(&view), [format!("{SUMMARY_HEAD}\n\nS")]);
}

#[test]
fn a_summary_up_to_the_first_message_keeps_every_later_one() {
    let c = conv(vec![compaction(1, CompactedBy::Papote, Some("S"))]);
    let t = texts(&compacted_view(&history(), &c));
    assert_eq!(&t[1..], ["one", "second", "two"]);
}

#[test]
fn only_provider_compactions_leave_the_history_whole() {
    let c = conv(vec![
        compaction(2, CompactedBy::Provider, None),
        compaction(4, CompactedBy::Provider, None),
    ]);
    assert_eq!(compacted_view(&history(), &c), history());
}

#[test]
fn an_empty_history_gives_an_empty_view() {
    let c = conv(vec![compaction(2, CompactedBy::Papote, Some("S"))]);
    assert!(compacted_view(&[], &c).is_empty());
}

#[test]
fn the_latest_summary_wins_even_when_its_message_is_gone() {
    // The newest summary's message was removed: the whole history, not an older summary.
    let c = conv(vec![
        compaction(2, CompactedBy::Papote, Some("S1")),
        compaction(9, CompactedBy::Papote, Some("S2")),
    ]);
    assert_eq!(compacted_view(&history(), &c), history());
}

#[test]
fn a_multibyte_summary_is_carried_whole() {
    let c = conv(vec![compaction(
        2,
        CompactedBy::Papote,
        Some("Résumé 日本 🎌"),
    )]);
    let t = texts(&compacted_view(&history(), &c));
    assert!(t[0].ends_with("\n\nRésumé 日本 🎌"));
}
