//! The store against real SQLite: in memory, and a file reopened as after a restart.

use super::SqliteStore;
use papote_core::agent_default::AgentDefault;
use papote_core::card::{Card, CardBody, CardStatus, TurnFailedData, TurnFailedReason};
use papote_core::conversation::{
    Conversation, ConversationState, PreparedBy, Turn, TurnStatus, Workspace, WorkspaceSettings,
};
use papote_core::feedback::{Feedback, Rating};
use papote_core::ids::{CardId, ConversationId, MessageId, RunId, WorkspaceSlug};
use papote_core::message::{Block, Message, MessageStatus, Role};
use papote_core::store::{ChangeSet, Store};
use papote_core::time::Timestamp;

fn id(n: u32) -> String {
    format!("{n:026}")
}

pub(crate) fn records() -> ChangeSet {
    let slug = WorkspaceSlug::parse("dev").unwrap();
    let conv_id = ConversationId::parse(&format!("c_{}", id(1))).unwrap();
    let run = RunId::parse(&format!("r_{}", id(2))).unwrap();
    let conv = Conversation {
        id: conv_id.clone(),
        workspace: Some(slug.clone()),
        title: "Hello".into(),
        tags: Vec::new(),
        meta: Vec::new(),
        state: ConversationState::Working,
        agent: "assistant".into(),
        provider: "anthropic".into(),
        model: "m".into(),
        effort: None,
        approval_mode: Default::default(),
        model_chosen: false,
        effort_chosen: false,
        cost_micros: 12,
        // The two messages below: the store sets it from them.
        message_count: 2,
        outside_session: None,
        next_message: None,
        compactions: Vec::new(),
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
        waiting_for_place_since: None,
        created_at: Timestamp(1),
        updated_at: Timestamp(2),
    };
    let turn = Turn {
        id: run.clone(),
        conversation_id: conv_id.clone(),
        status: TurnStatus::Running,
        steps: 1,
        step_allowance: 100,
        cost_micros: 12,
        cost_allowance_micros: 5_000_000,
        plan_micros: None,
        plan_mark: None,
        interrupted: false,
        started_at: Timestamp(1),
        ended_at: None,
        parent: None,
        handed_from: Vec::new(),
        unattended: false,
        pool: Some(run.clone()),
    };
    let messages = (3..5)
        .map(|n| {
            Message::new(
                MessageId::parse(&format!("m_{}", id(n))).unwrap(),
                conv_id.clone(),
                run.clone(),
                if n == 3 { Role::User } else { Role::Assistant },
                MessageStatus::Complete,
                Timestamp(n.into()),
                vec![Block::Text {
                    text: format!("text {n}"),
                }],
            )
        })
        .collect();
    let card = Card {
        id: CardId::parse(&format!("k_{}", id(5))).unwrap(),
        conversation_id: conv_id,
        owner: "papote".into(),
        tool_call_id: None,
        turn_id: run,
        created_at: Timestamp(5),
        settled_at: None,
        body: CardBody::TurnFailed(TurnFailedData {
            reason: TurnFailedReason::Interrupted,
            provider: "anthropic".into(),
            model: "m".into(),
            message: "restarted".into(),
            retry_after_seconds: None,
        }),
        fallback: "Turn failed".into(),
        status: Some(CardStatus::Pending),
        outcome: None,
    };
    ChangeSet {
        workspaces: vec![Workspace {
            slug,
            name: "Dev".into(),
            settings: WorkspaceSettings::default(),
            folder: None,
            avatar: None,
        }],
        conversations: vec![conv],
        messages_removed: Vec::new(),
        messages,
        turns: vec![turn],
        cards: vec![card],
        ..Default::default()
    }
}

fn rating(changes: &ChangeSet, message: Option<usize>, up: bool, at: i64) -> Feedback {
    Feedback {
        conversation_id: changes.conversations[0].id.clone(),
        message: message.map(|i| changes.messages[i].id.clone()),
        rating: if up { Rating::Up } else { Rating::Down },
        comment: Some("because".into()),
        created_at: Timestamp(at),
        updated_at: Timestamp(at),
    }
}

#[tokio::test]
async fn ratings_are_kept_per_target_replaced_removed_and_purged_with_the_conversation() {
    let store = SqliteStore::open_in_memory().unwrap();
    let changes = records();
    store.commit(changes.clone()).await.unwrap();
    let conv = &changes.conversations[0].id;
    assert!(store.feedback(conv).await.unwrap().is_empty());

    let whole = rating(&changes, None, true, 1);
    let reply = rating(&changes, Some(1), false, 2);
    store
        .commit(ChangeSet {
            feedback: vec![whole.clone(), reply.clone()],
            ..Default::default()
        })
        .await
        .unwrap();
    let mut saved = store.feedback(conv).await.unwrap();
    saved.sort_by_key(|f| f.created_at);
    assert_eq!(saved, [whole.clone(), reply.clone()]);

    // Setting again replaces.
    let edited = Feedback {
        rating: Rating::Up,
        comment: None,
        updated_at: Timestamp(9),
        ..reply.clone()
    };
    store
        .commit(ChangeSet {
            feedback: vec![edited.clone()],
            ..Default::default()
        })
        .await
        .unwrap();
    let saved = store.feedback(conv).await.unwrap();
    assert_eq!(saved.len(), 2);
    assert!(saved.contains(&edited) && saved.contains(&whole));

    // Removing deletes one target only; removing what is not there is no error.
    let gone = (conv.clone(), reply.message.clone());
    store
        .commit(ChangeSet {
            feedback_removed: vec![gone.clone(), gone],
            ..Default::default()
        })
        .await
        .unwrap();
    assert_eq!(store.feedback(conv).await.unwrap(), [whole]);

    store.purge_conversation(conv).await.unwrap();
    assert!(store.feedback(conv).await.unwrap().is_empty());
}

async fn check_reads(store: &SqliteStore, expected: &ChangeSet) {
    let conv = &expected.conversations[0];
    assert_eq!(store.workspaces().await.unwrap(), expected.workspaces);
    assert_eq!(
        store
            .workspace(conv.workspace.as_ref().unwrap())
            .await
            .unwrap()
            .as_ref(),
        expected.workspaces.first()
    );
    assert_eq!(
        store.conversation(&conv.id).await.unwrap().as_ref(),
        Some(conv)
    );
    assert_eq!(
        store
            .conversations(conv.workspace.as_ref().unwrap())
            .await
            .unwrap(),
        expected.conversations
    );
    assert_eq!(store.messages(&conv.id).await.unwrap(), expected.messages);
    assert_eq!(store.cards(&conv.id).await.unwrap(), expected.cards);
    let card = &expected.cards[0];
    assert_eq!(store.card(&card.id).await.unwrap().as_ref(), Some(card));
    let turn = &expected.turns[0];
    assert_eq!(store.turn(&turn.id).await.unwrap().as_ref(), Some(turn));
    assert_eq!(
        store.turns_with_status(TurnStatus::Running).await.unwrap(),
        expected.turns
    );
    assert!(
        store
            .turns_with_status(TurnStatus::Waiting)
            .await
            .unwrap()
            .is_empty()
    );
}

#[tokio::test]
async fn round_trips_every_record() {
    let store = SqliteStore::open_in_memory().unwrap();
    let changes = records();
    store.commit(changes.clone()).await.unwrap();
    check_reads(&store, &changes).await;
}

#[tokio::test]
async fn who_prepared_a_conversation_is_kept_in_its_row() {
    let store = SqliteStore::open_in_memory().unwrap();
    let mut changes = records();
    changes.conversations[0].prepared_by = Some(PreparedBy {
        conversation: ConversationId::parse(&format!("c_{}", id(9))).unwrap(),
        agent: "assistant".into(),
        shared_folder: true,
        started: false,
    });
    store.commit(changes.clone()).await.unwrap();
    let conv = &changes.conversations[0];
    assert_eq!(
        store.conversation(&conv.id).await.unwrap().as_ref(),
        Some(conv)
    );
    // The record is the JSON `body`: a row written before the field existed loads none.
    store
        .conn
        .lock()
        .unwrap()
        .execute(
            "UPDATE conversations SET body = json_remove(body, '$.preparedBy') WHERE id = ?1",
            [conv.id.as_str()],
        )
        .unwrap();
    let old = store.conversation(&conv.id).await.unwrap().unwrap();
    assert_eq!(old.prepared_by, None);
    assert_eq!(old.title, conv.title);
}

#[tokio::test]
async fn the_pool_a_turn_draws_on_is_kept_and_a_row_from_before_loads_none() {
    let store = SqliteStore::open_in_memory().unwrap();
    let changes = records();
    let turn = &changes.turns[0];
    assert!(turn.pool.is_some(), "the records draw on a pool");
    store.commit(changes.clone()).await.unwrap();
    let kept = store.turn(&turn.id).await.unwrap().unwrap();
    assert_eq!(kept.pool, turn.pool);
    // The record is the JSON `body`: a row written before the field existed loads none.
    store
        .conn
        .lock()
        .unwrap()
        .execute(
            "UPDATE turns SET body = json_remove(body, '$.pool') WHERE id = ?1",
            [turn.id.as_str()],
        )
        .unwrap();
    let old = store.turn(&turn.id).await.unwrap().unwrap();
    assert_eq!(old.pool, None);
    assert_eq!(old.steps, turn.steps);
}

#[tokio::test]
async fn a_commit_replaces_records_by_id() {
    let store = SqliteStore::open_in_memory().unwrap();
    let mut changes = records();
    store.commit(changes.clone()).await.unwrap();
    changes.turns[0].status = TurnStatus::Waiting;
    changes.messages[1].blocks.push(Block::Text {
        text: "more".into(),
    });
    store
        .commit(ChangeSet {
            turns: changes.turns.clone(),
            messages: changes.messages.clone(),
            ..Default::default()
        })
        .await
        .unwrap();
    assert!(
        store
            .turns_with_status(TurnStatus::Running)
            .await
            .unwrap()
            .is_empty()
    );
    assert_eq!(
        store.turns_with_status(TurnStatus::Waiting).await.unwrap(),
        changes.turns
    );
    let conv = &changes.conversations[0].id;
    assert_eq!(
        store.open_turn(conv).await.unwrap().as_ref(),
        changes.turns.last()
    );
    changes.turns[0].status = TurnStatus::Completed;
    store
        .commit(ChangeSet {
            turns: changes.turns.clone(),
            ..ChangeSet::default()
        })
        .await
        .unwrap();
    assert_eq!(store.open_turn(conv).await.unwrap(), None);
    assert_eq!(
        store.messages(&changes.conversations[0].id).await.unwrap(),
        changes.messages
    );
}

#[tokio::test]
async fn a_file_keeps_everything_across_a_reopen() {
    let dir = std::env::temp_dir().join(format!("papote-store-test-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("papote.db");
    let _ = std::fs::remove_file(&path);
    let changes = records();
    {
        let store = SqliteStore::open(&path).unwrap();
        store.commit(changes.clone()).await.unwrap();
    }
    let reopened = SqliteStore::open(&path).unwrap();
    check_reads(&reopened, &changes).await;
    drop(reopened);
    let _ = std::fs::remove_dir_all(&dir);
}

#[tokio::test]
async fn a_newer_database_is_refused() {
    let conn = rusqlite::Connection::open_in_memory().unwrap();
    conn.pragma_update(None, "user_version", 99).unwrap();
    assert!(SqliteStore::with(conn).is_err());
}

#[tokio::test]
async fn the_general_agent_default_is_kept_per_workspace_replaced_and_cleared() {
    let store = SqliteStore::open_in_memory().unwrap();
    let dev = WorkspaceSlug::parse("dev").unwrap();
    let other = WorkspaceSlug::parse("other").unwrap();
    let parse = |v| serde_json::from_value::<AgentDefault>(v).unwrap();
    assert_eq!(store.general_agent_default(&dev).await.unwrap(), None);
    let first = parse(serde_json::json!({ "provider": "anthropic" }));
    let second = parse(serde_json::json!({ "effort": "low", "approvalMode": "never" }));
    store
        .set_general_agent_default(&dev, Some(first))
        .await
        .unwrap();
    store
        .set_general_agent_default(&dev, Some(second.clone()))
        .await
        .unwrap();
    assert_eq!(
        store.general_agent_default(&dev).await.unwrap(),
        Some(second)
    );
    assert_eq!(store.general_agent_default(&other).await.unwrap(), None);
    store.set_general_agent_default(&dev, None).await.unwrap();
    assert_eq!(store.general_agent_default(&dev).await.unwrap(), None);
}

#[tokio::test]
async fn agent_defaults_are_kept_per_workspace_replaced_and_cleared() {
    let store = SqliteStore::open_in_memory().unwrap();
    let dev = WorkspaceSlug::parse("dev").unwrap();
    let other = WorkspaceSlug::parse("other").unwrap();
    let parse = |v| serde_json::from_value::<AgentDefault>(v).unwrap();
    let first = parse(serde_json::json!({ "provider": "anthropic", "model": "m" }));
    let second = parse(serde_json::json!({ "provider": "anthropic", "effort": "low" }));
    store
        .set_agent_default(&dev, "assistant", Some(first))
        .await
        .unwrap();
    store
        .set_agent_default(&dev, "assistant", Some(second.clone()))
        .await
        .unwrap();
    store
        .set_agent_default(&dev, "git.engineer", Some(second.clone()))
        .await
        .unwrap();
    let saved = store.agent_defaults(&dev).await.unwrap();
    assert_eq!(saved.len(), 2);
    assert_eq!(saved["assistant"], second, "replaced, not added");
    assert!(store.agent_defaults(&other).await.unwrap().is_empty());
    store
        .set_agent_default(&dev, "assistant", None)
        .await
        .unwrap();
    let saved = store.agent_defaults(&dev).await.unwrap();
    assert_eq!(saved.keys().collect::<Vec<_>>(), ["git.engineer"]);
    // Clearing what is not there is not an error.
    store
        .set_agent_default(&other, "assistant", None)
        .await
        .unwrap();
}

#[tokio::test]
async fn a_row_that_no_longer_decodes_is_skipped_from_a_listing_not_failing_it() {
    let store = SqliteStore::open_in_memory().unwrap();
    let changes = records();
    store.commit(changes.clone()).await.unwrap();
    let conv = &changes.conversations[0];
    {
        // Bodies of an older shape, written before a type changed without a migration.
        let conn = store.conn.lock().unwrap();
        conn.execute(
            "INSERT INTO conversations (id, workspace, body) VALUES ('c_old', 'dev', '{\"id\":1}')",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO messages (id, conversation_id, body) VALUES ('m_old', ?1, 'not json')",
            [conv.id.as_str()],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO conversations (id, workspace, body, deleted_at) \
             VALUES ('c_gone', 'dev', '[]', 5)",
            [],
        )
        .unwrap();
    }
    let slug = conv.workspace.as_ref().unwrap();
    assert_eq!(
        store.conversations(slug).await.unwrap(),
        changes.conversations
    );
    assert_eq!(
        store.all_conversations().await.unwrap(),
        changes.conversations
    );
    assert_eq!(store.messages(&conv.id).await.unwrap(), changes.messages);
    assert_eq!(store.deleted_conversations().await.unwrap(), []);
}

#[tokio::test]
async fn an_automations_hidden_run_is_in_no_listing_and_read_by_its_id() {
    let store = SqliteStore::open_in_memory().unwrap();
    let changes = records();
    let listed = changes.conversations[0].clone();
    let mut hidden = listed.clone();
    hidden.id = ConversationId::parse(&format!("c_{}", id(9))).unwrap();
    // The store counts the messages it holds: none here.
    hidden.message_count = 0;
    hidden.automation = Some(papote_core::automation::AutomationTag {
        plugin: papote_core::plugin::names::PluginId::parse("dashboard").unwrap(),
        key: "p_1".into(),
    });
    store.commit(changes).await.unwrap();
    store
        .commit(ChangeSet {
            conversations: vec![hidden.clone()],
            ..Default::default()
        })
        .await
        .unwrap();
    let slug = listed.workspace.clone().unwrap();
    let only_listed = std::slice::from_ref(&listed);
    assert_eq!(store.conversations(&slug).await.unwrap(), only_listed);
    assert_eq!(store.all_conversations().await.unwrap(), only_listed);
    // Read by its id, header and all, and gone for good once purged.
    let read = store.conversation(&hidden.id).await.unwrap();
    assert_eq!(read, Some(hidden.clone()));
    store.purge_conversation(&hidden.id).await.unwrap();
    assert_eq!(store.conversation(&hidden.id).await.unwrap(), None);
    assert_eq!(store.deleted_conversations().await.unwrap(), []);
}
