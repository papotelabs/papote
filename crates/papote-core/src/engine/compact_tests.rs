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
        own_working_folder: false,
        working_folder: None,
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
