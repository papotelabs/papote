// A failing unwrap is a failing test.
#![allow(clippy::unwrap_used)]

use super::fold::Folded;
use super::*;
use crate::conversation::Conversation;
use crate::fakes::{MemoryStore, block_on};
use crate::ids::{MessageId, RunId, ToolCallId, WorkspaceSlug};
use crate::message::{Block, Message, MessageStatus, Role};
use crate::store::{ChangeSet, Store};
use serde_json::json;

pub(super) fn query(typed: &str) -> SearchQuery {
    SearchQuery::parse(typed).unwrap()
}

fn conversation(n: u32, workspace: &str, title: &str, updated: i64) -> Conversation {
    serde_json::from_value(json!({
        "id": format!("c_{n:026}"), "workspace": workspace, "title": title,
        "state": "your-turn", "provider": "demo", "model": "demo", "costMicros": 0,
        "createdAt": 1, "updatedAt": updated,
    }))
    .unwrap()
}

fn message(conv: &Conversation, n: u32, role: Role, blocks: Vec<Block>) -> Message {
    Message {
        id: MessageId::parse(&format!("m_{n:026}")).unwrap(),
        conversation_id: conv.id.clone(),
        turn_id: RunId::parse(&format!("r_{:026}", 1)).unwrap(),
        role,
        status: MessageStatus::Complete,
        created_at: crate::time::Timestamp(n.into()),
        blocks,
        prompt_sources: None,
        agent: None,
    }
}

fn said(conv: &Conversation, n: u32, role: Role, text: &str) -> Message {
    message(conv, n, role, vec![Block::Text { text: text.into() }])
}

/// The part of a snippet its offsets mark, read as JavaScript would (UTF-16 units).
pub(super) fn marked(snippet: &HitSnippet) -> String {
    let units: Vec<u16> = snippet.text.encode_utf16().collect();
    String::from_utf16(&units[snippet.start as usize..snippet.end as usize]).unwrap()
}

#[test]
fn folding_drops_accents_and_case_in_every_script() {
    assert_eq!(fold("Crème Brûlée"), "creme brulee");
    assert_eq!(fold("Cre\u{300}me"), "creme");
    assert_eq!(fold("ÉTÉ İstanbul"), "ete istanbul");
    assert_eq!(fold("Ελληνικά ΟΔΟΣ"), "ελληνικα οδοσ");
    assert_eq!(fold("Ёлка Й"), "елка и");
    assert_eq!(fold("Việt Nam"), "viet nam");
    // Not letters with accents: kept as they are.
    assert_eq!(fold("Straße 日本語 👍🏽 a\0b"), "straße 日本語 👍🏽 a b");
}

#[test]
fn a_query_is_its_folded_words_and_nothing_else() {
    let q = query("  Crème   BRÛLÉE ");
    assert_eq!(q.words(), ["creme", "brulee"]);
    assert_eq!(q.phrase(), "creme brulee");
    // A word held in another, or typed twice, is looked for once.
    assert_eq!(query("work worktree work").words(), ["worktree"]);
    assert_eq!(query("a a").words(), ["a"]);
    for nothing in ["", "   ", "\n\t", "\u{301}"] {
        assert_eq!(SearchQuery::parse(nothing), None, "{nothing:?}");
    }
    // Only the first 200 characters are read.
    let long = format!("{} tail", "x".repeat(QUERY_MAX_CHARS));
    assert_eq!(query(&long).words(), ["x".repeat(QUERY_MAX_CHARS)]);
    assert!(query("NEVER main").matches("never the main worktree"));
    assert!(!query("never mine").matches("never the main worktree"));
}

#[test]
fn only_the_prose_of_a_person_or_an_agent_is_searched() {
    let c = conversation(1, "dev", "", 1);
    let call = ToolCallId("toolu_1".into());
    let mixed = message(
        &c,
        1,
        Role::Assistant,
        vec![
            Block::Thinking {
                text: "secret reasoning".into(),
                signature: None,
            },
            Block::Text {
                text: " First part. ".into(),
            },
            Block::ToolCall {
                id: call.clone(),
                name: "files.read".into(),
                input: json!({ "path": "hidden.rs" }),
                started_at: None,
            },
            Block::Text {
                text: "Second part.".into(),
            },
        ],
    );
    assert_eq!(
        searchable(&mixed).as_deref(),
        Some("First part.\n\nSecond part.")
    );
    let result = message(
        &c,
        2,
        Role::Tool,
        vec![Block::ToolResult {
            tool_call_id: call,
            content: "the file's text".into(),
            is_error: false,
            command: None,
            failure: None,
            images: Vec::new(),
        }],
    );
    assert_eq!(searchable(&result), None);
    assert_eq!(searchable(&said(&c, 3, Role::Tool, "never prose")), None);
    assert_eq!(searchable(&said(&c, 4, Role::Assistant, "  \n ")), None);

    // A message another conversation's agent sent: its words, not Papote's marker lines.
    let from = crate::send_message::Sender {
        conversation: &c.id,
        title: "Caller",
        agent: "assistant",
    };
    let sent = crate::send_message::incoming_text(&from, "Please rebase.");
    assert_eq!(
        searchable(&said(&c, 5, Role::User, &sent)).as_deref(),
        Some("Please rebase.")
    );

    let long = "é".repeat(TEXT_MAX_CHARS + 5);
    let cut = searchable(&said(&c, 6, Role::User, &long)).unwrap();
    assert_eq!(cut.chars().count(), TEXT_MAX_CHARS);
}

#[test]
fn a_snippet_marks_the_first_match_in_utf16_units() {
    let s = snippet_of("Deploy 🚀 the Crème brûlée today", &query("creme")).unwrap();
    assert_eq!(s.text, "Deploy 🚀 the Crème brûlée today");
    // The rocket is two UTF-16 units, one character.
    assert_eq!((s.start, s.end), (14, 19));
    assert_eq!(marked(&s), "Crème");

    // The whole query where the text holds it, else its first word found.
    let s = snippet_of(
        "the main\n\n worktree and the worktree",
        &query("the worktree"),
    )
    .unwrap();
    assert_eq!(s.text, "the main worktree and the worktree");
    assert_eq!(marked(&s), "the worktree");
    let s = snippet_of("a worktree, then the rest", &query("the worktree")).unwrap();
    assert_eq!(marked(&s), "worktree");

    // A decomposed accent stays with its letter, and an emoji is never cut in two.
    let s = snippet_of("un cafe\u{301} noir", &query("cafe")).unwrap();
    assert_eq!(marked(&s), "cafe\u{301}");
    let s = snippet_of("👨‍👩‍👧 family 👍🏽 ok", &query("ok")).unwrap();
    assert_eq!(marked(&s), "ok");

    assert_eq!(snippet_of("nothing here", &query("absent")), None);
}

#[test]
fn a_long_message_is_cut_around_the_match_between_words() {
    let before = "word ".repeat(60);
    let after = " more".repeat(60);
    let text = format!("{before}NEEDLE{after}");
    let s = snippet_of(&text, &query("needle")).unwrap();
    assert_eq!(marked(&s), "NEEDLE");
    assert!(
        s.text.starts_with("…word ") && s.text.ends_with("more…"),
        "{}",
        s.text
    );
    assert!(
        s.text.chars().count() <= SNIPPET_MAX_CHARS + 2,
        "{}",
        s.text
    );
    // Enough before the match to read it in a row one line high.
    assert!((s.start as usize) < 60, "{}", s.start);

    // Text with no space at all is cut where it must be, and a match longer than the excerpt
    // is marked up to its end.
    let run = "é".repeat(400);
    let s = snippet_of(&format!("{run}needle{run}"), &query("needle")).unwrap();
    assert_eq!(marked(&s), "needle");
    assert!(s.text.starts_with('…') && s.text.ends_with('…'));
    let s = snippet_of(&"ab".repeat(200), &query(&"ab".repeat(100))).unwrap();
    assert_eq!((s.start, s.end), (0, SNIPPET_MAX_CHARS as u32));
    assert_eq!(s.text.chars().count(), SNIPPET_MAX_CHARS + 1);
}

#[test]
fn a_letter_with_more_marks_than_the_excerpt_holds_keeps_the_bound() {
    let marks = "\u{301}".repeat(1000);
    // The match itself is that letter: cut at the bound, marked up to the cut.
    let s = snippet_of(&format!("a{marks} tail"), &query("a")).unwrap();
    assert_eq!(s.text.chars().count(), SNIPPET_MAX_CHARS + 1);
    assert!(s.text.ends_with('…'));
    assert_eq!((s.start, s.end), (0, SNIPPET_MAX_CHARS as u32));
    assert_eq!(
        marked(&s),
        format!("a{}", &marks[..2 * (SNIPPET_MAX_CHARS - 1)])
    );
    // The letter after the match: the excerpt ends before it rather than run through it.
    let s = snippet_of(&format!("ab{marks}"), &query("a")).unwrap();
    assert_eq!(s.text, "a…");
    assert_eq!(marked(&s), "a");
    // Before the match, the lead stops at the match whatever the marks.
    let s = snippet_of(&format!("x{marks}needle"), &query("needle")).unwrap();
    assert!(
        s.text.chars().count() <= SNIPPET_MAX_CHARS + 2,
        "{}",
        s.text
    );
    assert_eq!(marked(&s), "needle");
}

#[test]
fn folded_offsets_map_back_to_whole_characters() {
    let folded = Folded::of("İx e\u{301}\u{302}Z");
    assert_eq!(folded.text, "ix ez");
    // `i` is the whole of `İ`; `e` takes both of its marks.
    assert_eq!(folded.source_range(0, 1), (0, 2));
    assert_eq!(folded.source_range(3, 4), (4, 9));
    assert_eq!(folded.source_range(3, 5), (4, 10));
}

#[test]
fn titles_rank_first_then_messages_newest_activity_first() {
    let old_title = conversation(1, "dev", "Worktree preview", 10);
    let new_title = conversation(2, "dev", "End a WORKTREE", 30);
    let in_message = conversation(3, "dev", "Prepush rules", 50);
    let both = conversation(4, "dev", "Worktrees", 20);
    let neither = conversation(5, "dev", "Unrelated", 60);
    let listed = vec![
        (old_title.clone(), vec![]),
        (new_title.clone(), vec![]),
        (
            in_message.clone(),
            vec![
                said(&in_message, 1, Role::User, "never the main worktree"),
                said(&in_message, 2, Role::Assistant, "The worktree is clean."),
                said(&in_message, 3, Role::Assistant, "Nothing else."),
            ],
        ),
        (
            both.clone(),
            vec![said(&both, 4, Role::User, "one worktree each")],
        ),
        (
            neither.clone(),
            vec![said(&neither, 5, Role::User, "work on the tree")],
        ),
    ];
    let answer = find(&listed, &query("worktree"), 10);
    let ids: Vec<_> = answer.results.iter().map(|h| h.id.clone()).collect();
    assert_eq!(ids, [new_title.id, both.id, old_title.id, in_message.id]);
    assert_eq!(answer.total, 4);
    // The reference reads every message: never partial.
    assert!(!answer.partial);
    // A title match has a snippet only when a message matches too; the newest one is shown.
    assert_eq!(answer.results[0].snippet, None);
    assert_eq!(
        answer.results[1].snippet.as_ref().map(marked).as_deref(),
        Some("worktree")
    );
    assert_eq!(
        answer.results[3].snippet.as_ref().map(|s| s.text.as_str()),
        Some("The worktree is clean.")
    );
    assert_eq!(answer.results[3].title, "Prepush rules");
    assert_eq!(answer.results[3].last_activity, in_message.updated_at);

    // The total counts every match, whatever the limit; a limit outside 1 to 100 is read as
    // the nearest of them.
    let cut = find(&listed, &query("worktree"), 2);
    assert_eq!((cut.results.len(), cut.total), (2, 4));
    assert_eq!(find(&listed, &query("worktree"), 0).results.len(), 1);
    assert_eq!(find(&listed, &query("worktree"), 5000).results.len(), 4);
}

#[test]
fn every_word_must_be_in_the_title_or_in_one_same_message() {
    let c = conversation(1, "dev", "Release notes", 10);
    let listed = vec![(
        c.clone(),
        vec![
            said(&c, 1, Role::User, "ship the beta"),
            said(&c, 2, Role::Assistant, "tagged on Friday"),
        ],
    )];
    assert_eq!(find(&listed, &query("beta ship"), 10).total, 1);
    assert_eq!(find(&listed, &query("notes release"), 10).total, 1);
    // Split between two messages, or between the title and a message: no match.
    assert_eq!(find(&listed, &query("beta friday"), 10).total, 0);
    assert_eq!(find(&listed, &query("release beta"), 10).total, 0);
}

#[test]
fn a_store_searches_only_the_workspace_asked() {
    let store = MemoryStore::default();
    let here = conversation(1, "dev", "Budget", 10);
    let there = conversation(2, "ops", "Budget", 20);
    block_on(store.commit(ChangeSet {
        messages: vec![
            said(&here, 1, Role::User, "the budget of dev"),
            said(&there, 2, Role::User, "the budget of ops"),
        ],
        conversations: vec![here.clone(), there],
        ..Default::default()
    }))
    .unwrap();
    let dev = WorkspaceSlug::parse("dev").unwrap();
    let answer = block_on(store.search_conversations(&dev, &query("budget"), 10)).unwrap();
    assert_eq!(answer.total, 1);
    assert_eq!(answer.results[0].id, here.id);
    assert_eq!(
        answer.results[0].snippet.as_ref().map(|s| s.text.as_str()),
        Some("the budget of dev")
    );
}
