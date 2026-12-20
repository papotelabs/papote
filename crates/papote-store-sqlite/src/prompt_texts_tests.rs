//! The instruction texts against real SQLite: kept with the message naming them and read back
//! exactly, once per fingerprint, only through a conversation that was given them, and dropped
//! with the last message naming them (a purge, a removal, a message saved again with another
//! record). Migration 36 on a database that
//! already holds records.

use crate::schema::{MIGRATIONS, run_steps};
use crate::tests::records;
use crate::{SqliteStore, backend};
use papote_core::ids::{ConversationId, MessageId};
use papote_core::prompt_sources::{PromptSource, PromptSourceKind as Kind, PromptSources};
use papote_core::prompt_texts::{PromptText, PromptTextStore};
use papote_core::store::{ChangeSet, Store};
use rusqlite::Connection;

const RULES: &str = "Rules.\n";

/// The record of a call sent `system`, made of the rules and the agent file `agent`, and the
/// texts the engine saves with it.
fn call(system: &str, agent: &str) -> (PromptSources, Vec<PromptText>) {
    let sources = vec![
        PromptSource::papote(Kind::Rules, "crates/papote-core/src/rules.md", RULES),
        PromptSource::workspace(Kind::Agent, ".papote/agents/a.md", agent),
    ];
    let texts = [RULES, agent, system].map(PromptText::of).to_vec();
    (PromptSources::new(system, sources), texts)
}

fn conversation(n: u32) -> ConversationId {
    ConversationId::parse(&format!("c_{n:026}")).unwrap()
}

/// Conversation `n` of `dev` with one answer, message `10 * n`, carrying `record`.
fn answer_in(n: u32, record: &PromptSources, texts: Vec<PromptText>) -> ChangeSet {
    let seed = records();
    let mut conv = seed.conversations[0].clone();
    conv.id = conversation(n);
    let mut answer = seed.messages[1].clone();
    answer.id = MessageId::parse(&format!("m_{:026}", 10 * n)).unwrap();
    answer.conversation_id = conv.id.clone();
    answer.prompt_sources = Some(record.clone());
    ChangeSet {
        conversations: vec![conv],
        messages: vec![answer],
        prompt_texts: texts,
        ..Default::default()
    }
}

/// How many texts and how many refs are kept.
async fn kept(store: &SqliteStore) -> (i64, i64) {
    store
        .run(|conn| {
            conn.query_row(
                "SELECT (SELECT COUNT(*) FROM prompt_texts), \
                        (SELECT COUNT(*) FROM prompt_text_refs)",
                [],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .map_err(backend)
        })
        .await
        .unwrap()
}

async fn text(store: &SqliteStore, n: u32, fingerprint: &str) -> Option<String> {
    store
        .prompt_text(&conversation(n), fingerprint)
        .await
        .unwrap()
}

#[tokio::test]
async fn the_texts_of_a_call_are_read_back_exactly_after_a_restart() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("papote.db");
    // An agent file as read from a Windows checkout: kept as read.
    let (record, texts) = call(
        "Rules.\n\nBe brief.",
        "---\r\nname: a\r\n---\r\nBe brief.\r\n",
    );
    {
        let store = SqliteStore::open(&path).unwrap();
        store.commit(answer_in(1, &record, texts)).await.unwrap();
    }
    let store = SqliteStore::open(&path).unwrap();
    assert_eq!(
        text(&store, 1, &record.fingerprint).await.as_deref(),
        Some("Rules.\n\nBe brief.")
    );
    let [rules, agent] = &record.sources[..] else {
        panic!("{record:?}");
    };
    assert_eq!(
        text(&store, 1, &rules.fingerprint).await.as_deref(),
        Some(RULES)
    );
    assert_eq!(
        text(&store, 1, &agent.fingerprint).await.as_deref(),
        Some("---\r\nname: a\r\n---\r\nBe brief.\r\n")
    );
    assert_eq!(kept(&store).await, (3, 3));
}

#[tokio::test]
async fn a_text_is_kept_once_and_the_first_one_kept_stays() {
    let store = SqliteStore::open_in_memory().unwrap();
    let (record, texts) = call("One prompt.", "Agent.\n");
    store
        .commit(answer_in(1, &record, texts.clone()))
        .await
        .unwrap();
    assert_eq!(kept(&store).await, (3, 3));

    // The same call again in the conversation, as each of its steps saves it: nothing new.
    let mut again = answer_in(1, &record, texts);
    again.messages[0].id = MessageId::parse(&format!("m_{:026}", 11)).unwrap();
    store.commit(again).await.unwrap();
    assert_eq!(kept(&store).await, (3, 3));

    // Another conversation given the same files and another prompt: one text more, and the
    // agent file read with other line ends (the same fingerprint) does not replace the first.
    let (other, mut texts) = call("Another prompt.", "Agent.\r\n");
    assert_eq!(other.sources, record.sources);
    texts.push(PromptText::of("Named by no message."));
    store.commit(answer_in(2, &other, texts)).await.unwrap();
    assert_eq!(
        kept(&store).await,
        (4, 6),
        "4 texts; 3 refs per conversation"
    );
    let agent = &record.sources[1].fingerprint;
    assert_eq!(text(&store, 2, agent).await.as_deref(), Some("Agent.\n"));
    let unnamed = PromptText::of("Named by no message.").fingerprint;
    assert_eq!(text(&store, 2, &unnamed).await, None);
}

#[tokio::test]
async fn a_text_is_read_only_through_a_conversation_that_names_it() {
    let store = SqliteStore::open_in_memory().unwrap();
    let (first, texts) = call("First prompt.", "First agent.\n");
    store.commit(answer_in(1, &first, texts)).await.unwrap();
    let (second, texts) = call("Second prompt.", "Second agent.\n");
    store.commit(answer_in(2, &second, texts)).await.unwrap();

    let rules = &first.sources[0].fingerprint;
    for n in [1, 2] {
        assert_eq!(text(&store, n, rules).await.as_deref(), Some(RULES));
    }
    for own in [&first.fingerprint, &first.sources[1].fingerprint] {
        assert!(text(&store, 1, own).await.is_some());
        assert_eq!(text(&store, 2, own).await, None, "another conversation's");
        assert_eq!(text(&store, 3, own).await, None, "no such conversation");
    }
    // An answer with no record, and a record saved without its texts (as before they were
    // kept): nothing is written for the first, a ref and no text for the second.
    let before = kept(&store).await;
    store.commit(records()).await.unwrap();
    assert_eq!(kept(&store).await, before);
    let (old, _) = call("An older prompt.", "An older agent.\n");
    store.commit(answer_in(4, &old, Vec::new())).await.unwrap();
    assert_eq!(kept(&store).await, (before.0, before.1 + 3));
    assert_eq!(text(&store, 4, &old.fingerprint).await, None, "not stored");
    assert_eq!(text(&store, 4, rules).await.as_deref(), Some(RULES));
}

#[tokio::test]
async fn a_purge_drops_the_texts_no_other_conversation_names() {
    let store = SqliteStore::open_in_memory().unwrap();
    let (first, texts) = call("First prompt.", "First agent.\n");
    store.commit(answer_in(1, &first, texts)).await.unwrap();
    let (second, texts) = call("Second prompt.", "Second agent.\n");
    store.commit(answer_in(2, &second, texts)).await.unwrap();
    assert_eq!(kept(&store).await, (5, 6));

    store.purge_conversation(&conversation(1)).await.unwrap();
    assert_eq!(kept(&store).await, (3, 3), "the rules are still named");
    let rules = &first.sources[0].fingerprint;
    assert_eq!(text(&store, 2, rules).await.as_deref(), Some(RULES));
    assert!(text(&store, 2, &second.fingerprint).await.is_some());
    assert_eq!(text(&store, 1, rules).await, None);

    // A conversation with nothing kept is purged without touching the rest.
    store.commit(records()).await.unwrap();
    store
        .purge_conversation(&records().conversations[0].id)
        .await
        .unwrap();
    assert_eq!(kept(&store).await, (3, 3));

    store.purge_conversation(&conversation(2)).await.unwrap();
    assert_eq!(kept(&store).await, (0, 0));
}

#[tokio::test]
async fn removing_a_message_drops_the_texts_it_alone_named() {
    let store = SqliteStore::open_in_memory().unwrap();
    let (first, texts) = call("First prompt.", "Agent.\n");
    let saved = answer_in(1, &first, texts);
    let conv = saved.conversations[0].id.clone();
    let answer = saved.messages[0].clone();
    store.commit(saved).await.unwrap();
    // A later answer of the conversation, given the same files and another prompt.
    let (second, texts) = call("Second prompt.", "Agent.\n");
    let mut later = answer_in(1, &second, texts);
    later.messages[0].id = MessageId::parse(&format!("m_{:026}", 11)).unwrap();
    let later_id = later.messages[0].id.clone();
    store.commit(later).await.unwrap();
    assert_eq!(kept(&store).await, (4, 4));

    // Removed and saved again under another id in one set: it still names its texts.
    let mut moved = answer.clone();
    moved.id = MessageId::parse(&format!("m_{:026}", 12)).unwrap();
    let set = ChangeSet {
        messages_removed: vec![(conv.clone(), answer.id.clone())],
        messages: vec![moved.clone()],
        ..Default::default()
    };
    store.commit(set).await.unwrap();
    assert_eq!(kept(&store).await, (4, 4));

    // Removed for good: its prompt goes, the files the other answer names stay.
    let set = ChangeSet {
        messages_removed: vec![(conv.clone(), moved.id.clone())],
        ..Default::default()
    };
    store.commit(set).await.unwrap();
    assert_eq!(kept(&store).await, (3, 3));
    assert_eq!(text(&store, 1, &first.fingerprint).await, None);
    assert!(text(&store, 1, &second.fingerprint).await.is_some());
    assert_eq!(
        text(&store, 1, &first.sources[1].fingerprint)
            .await
            .as_deref(),
        Some("Agent.\n")
    );

    let set = ChangeSet {
        messages_removed: vec![(conv, later_id)],
        ..Default::default()
    };
    store.commit(set).await.unwrap();
    assert_eq!(kept(&store).await, (0, 0));
}

/// A set that only saves a message again, removing none: what its saved row alone named goes.
#[tokio::test]
async fn saving_a_message_again_drops_the_texts_it_no_longer_names() {
    let store = SqliteStore::open_in_memory().unwrap();
    let (first, texts) = call("First prompt.", "First agent.\n");
    let saved = answer_in(1, &first, texts.clone());
    let answer = saved.messages[0].clone();
    store.commit(saved).await.unwrap();
    // A later answer of the conversation, given the same files and another prompt, and
    // another conversation given the first call whole.
    let (second, second_texts) = call("Second prompt.", "First agent.\n");
    let mut later = answer_in(1, &second, second_texts);
    later.messages[0].id = MessageId::parse(&format!("m_{:026}", 11)).unwrap();
    store.commit(later).await.unwrap();
    store.commit(answer_in(2, &first, texts)).await.unwrap();
    assert_eq!(kept(&store).await, (4, 7));
    let again = |record: Option<&PromptSources>, texts: Vec<PromptText>| {
        let mut message = answer.clone();
        message.prompt_sources = record.cloned();
        ChangeSet {
            messages: vec![message],
            prompt_texts: texts,
            ..Default::default()
        }
    };

    // Saved again as it is, as each step of its call does: nothing moves.
    store.commit(again(Some(&first), Vec::new())).await.unwrap();
    assert_eq!(kept(&store).await, (4, 7));

    // Saved again with another record: its first prompt is no longer read through this
    // conversation and stays for the other one; the file the later answer names stays here.
    let (third, third_texts) = call("Third prompt.", "Third agent.\n");
    store
        .commit(again(Some(&third), third_texts))
        .await
        .unwrap();
    assert_eq!(kept(&store).await, (6, 8));
    assert_eq!(text(&store, 1, &first.fingerprint).await, None);
    assert!(text(&store, 2, &first.fingerprint).await.is_some());
    let agent = &first.sources[1].fingerprint;
    assert!(text(&store, 1, agent).await.is_some(), "the later answer's");
    assert!(text(&store, 1, &third.fingerprint).await.is_some());

    // Saved again with no record: the texts it alone named are dropped.
    store.commit(again(None, Vec::new())).await.unwrap();
    assert_eq!(kept(&store).await, (4, 6));
    for gone in [&third.fingerprint, &third.sources[1].fingerprint] {
        assert_eq!(text(&store, 1, gone).await, None);
    }
    assert!(text(&store, 1, &second.fingerprint).await.is_some());
    assert!(text(&store, 1, agent).await.is_some());
    store.purge_conversation(&conversation(2)).await.unwrap();
    assert_eq!(kept(&store).await, (3, 3), "the first prompt went last");
}

/// Migration 36 on a database whose answers already carry records: their fingerprints are
/// named from then on (no text was ever kept for them), and no body, however it is shaped,
/// stops the step.
#[tokio::test]
async fn the_migration_names_the_records_already_saved_and_survives_any_body() {
    let mut conn = Connection::open_in_memory().unwrap();
    run_steps(&mut conn, &MIGRATIONS[..35], 0).unwrap();
    let (record, texts) = call("An older prompt.", "Agent.\n");
    let old = answer_in(1, &record, Vec::new());
    let good = serde_json::to_string(&old.messages[0]).unwrap();
    let bodies = [
        ("m_good", "c_00000000000000000000000001", good.as_str()),
        (
            "m_text",
            "c_hostile",
            "not json, yet it says \"promptSources\"",
        ),
        ("m_number", "c_hostile", r#"{"promptSources": 5}"#),
        (
            "m_string",
            "c_hostile",
            r#"{"promptSources": {"sources": "nope"}}"#,
        ),
        (
            "m_mixed",
            "c_hostile",
            r#"{"promptSources": {"fingerprint": 7,
                "sources": ["x", 3, null, {"fingerprint": null}, {"fingerprint": "abc"}]}}"#,
        ),
        ("m_none", "c_hostile", r#"{"blocks": []}"#),
    ];
    for (id, conv, body) in bodies {
        conn.execute(
            "INSERT INTO messages (id, conversation_id, body) VALUES (?1, ?2, ?3)",
            [id, conv, body],
        )
        .unwrap();
    }

    let store = SqliteStore::with(conn).unwrap();
    assert_eq!(store.version(), MIGRATIONS.len());
    assert_eq!(kept(&store).await, (0, 4), "the record's three, and `abc`");
    let rules = &record.sources[0].fingerprint;
    assert_eq!(text(&store, 1, rules).await, None, "never kept: not stored");

    // A call made since is given the same rules: the older answer reads them too.
    store.commit(answer_in(2, &record, texts)).await.unwrap();
    assert_eq!(text(&store, 1, rules).await.as_deref(), Some(RULES));
    assert_eq!(
        text(&store, 1, &record.fingerprint).await.as_deref(),
        Some("An older prompt.")
    );
    store.purge_conversation(&conversation(2)).await.unwrap();
    assert_eq!(text(&store, 1, rules).await.as_deref(), Some(RULES));
    store.purge_conversation(&conversation(1)).await.unwrap();
    assert_eq!(kept(&store).await, (0, 1), "only the hostile body's `abc`");
}
