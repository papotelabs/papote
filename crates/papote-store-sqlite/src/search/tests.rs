//! The search against real SQLite, checked against the core's reference search over the same
//! records in memory ([`papote_core::conversation_search::find`], through `MemoryStore`).

use super::find;
use crate::SqliteStore;
use crate::tests::records;
use papote_core::conversation::{CompactedBy, Compaction, Conversation, ConversationState};
use papote_core::conversation_search::{ConversationSearchAnswer, HitSnippet, SearchQuery};
use papote_core::fakes::MemoryStore;
use papote_core::ids::{ConversationId, MessageId, WorkspaceSlug};
use papote_core::message::{Block, Message, MessageStatus, Role};
use papote_core::store::{ChangeSet, Store};
use papote_core::time::Timestamp;

pub(super) fn conv(n: u32, workspace: &str, title: &str, updated: i64) -> Conversation {
    let mut c = records().conversations.remove(0);
    c.id = ConversationId::parse(&format!("c_{n:026}")).unwrap();
    c.workspace = Some(WorkspaceSlug::parse(workspace).unwrap());
    c.title = title.into();
    c.state = ConversationState::YourTurn;
    c.updated_at = Timestamp(updated);
    c
}

pub(super) fn said(c: &Conversation, n: u32, role: Role, text: &str) -> Message {
    let mut m = records().messages.remove(0);
    m.id = MessageId::parse(&format!("m_{n:026}")).unwrap();
    m.conversation_id = c.id.clone();
    m.role = role;
    m.blocks = vec![Block::Text { text: text.into() }];
    m
}

fn slug(s: &str) -> WorkspaceSlug {
    WorkspaceSlug::parse(s).unwrap()
}

/// The same records in SQLite and in memory.
struct Both {
    sqlite: SqliteStore,
    memory: MemoryStore,
}

impl Both {
    fn new() -> Self {
        Self {
            sqlite: SqliteStore::open_in_memory().unwrap(),
            memory: MemoryStore::default(),
        }
    }

    async fn commit(&self, changes: ChangeSet) {
        self.memory.commit(changes.clone()).await.unwrap();
        self.sqlite.commit(changes).await.unwrap();
    }

    /// The answer of both, which must be the same.
    async fn search(&self, workspace: &str, typed: &str, limit: u32) -> ConversationSearchAnswer {
        let query = SearchQuery::parse(typed).unwrap();
        let slug = slug(workspace);
        let indexed = self
            .sqlite
            .search_conversations(&slug, &query, limit)
            .await
            .unwrap();
        let reference = self
            .memory
            .search_conversations(&slug, &query, limit)
            .await
            .unwrap();
        assert_eq!(indexed, reference, "{typed:?}");
        indexed
    }

    async fn titles(&self, workspace: &str, typed: &str) -> Vec<String> {
        let answer = self.search(workspace, typed, 100).await;
        answer.results.into_iter().map(|h| h.title).collect()
    }
}

/// The part of a snippet its offsets mark, read as JavaScript would (UTF-16 units).
fn marked(snippet: &HitSnippet) -> String {
    let units: Vec<u16> = snippet.text.encode_utf16().collect();
    String::from_utf16(&units[snippet.start as usize..snippet.end as usize]).unwrap()
}

/// Three conversations in `dev`, one in `ops`.
async fn world() -> (Both, Vec<Conversation>) {
    let both = Both::new();
    let prepush = conv(1, "dev", "Prepush rules", 40);
    let creme = conv(2, "dev", "Crème brûlée", 30);
    let mut ended = conv(3, "dev", "Worktree preview", 20);
    ended.state = ConversationState::Ended;
    let ops = conv(4, "ops", "Worktree in ops", 50);
    let messages = vec![
        said(
            &prepush,
            1,
            Role::User,
            "Run it in the checkout you push from.",
        ),
        said(
            &prepush,
            2,
            Role::Assistant,
            "Never the main worktree 🚀, I checked.",
        ),
        said(&creme, 3, Role::User, "La recette de la CRÈME est prête"),
        said(&creme, 4, Role::Assistant, "Go: a b, c."),
        said(&ended, 5, Role::User, "wait for the first build"),
        said(&ops, 6, Role::User, "the main worktree of ops"),
    ];
    let all = vec![prepush, creme, ended, ops];
    both.commit(ChangeSet {
        conversations: all.clone(),
        messages,
        ..Default::default()
    })
    .await;
    (both, all)
}

#[tokio::test]
async fn titles_come_first_then_messages_within_the_workspace_asked() {
    let (both, all) = world().await;
    let answer = both.search("dev", "worktree", 10).await;
    assert_eq!(answer.total, 2);
    // The ended one is found, by its title; then the one a message matches.
    assert_eq!(answer.results[0].id, all[2].id);
    assert_eq!(answer.results[0].state, ConversationState::Ended);
    assert_eq!(answer.results[0].snippet, None);
    assert_eq!(answer.results[1].id, all[0].id);
    assert_eq!(answer.results[1].last_activity, Timestamp(40));
    let snippet = answer.results[1].snippet.clone().unwrap();
    assert_eq!(snippet.text, "Never the main worktree 🚀, I checked.");
    assert_eq!(marked(&snippet), "worktree");
    // Nothing of another workspace, by title or by message.
    assert_eq!(both.titles("ops", "worktree").await, ["Worktree in ops"]);
    assert_eq!(both.titles("dev", "ops").await, Vec::<String>::new());
    assert_eq!(both.titles("none", "worktree").await, Vec::<String>::new());
}

#[tokio::test]
async fn words_match_whatever_their_case_accents_and_length() {
    let (both, _) = world().await;
    for typed in ["creme", "CRÈME", "cre\u{300}me", "Brulee crem"] {
        assert_eq!(both.titles("dev", typed).await, ["Crème brûlée"], "{typed}");
    }
    // Every word in one same message; a word of one or two characters counts too.
    assert_eq!(both.titles("dev", "prête recette").await, ["Crème brûlée"]);
    assert_eq!(
        both.titles("dev", "checkout pu it").await,
        ["Prepush rules"]
    );
    assert_eq!(both.titles("dev", "c. b,").await, ["Crème brûlée"]);
    assert_eq!(both.titles("dev", "🚀").await, ["Prepush rules"]);
    assert_eq!(
        both.titles("dev", "checkout worktree").await,
        Vec::<String>::new()
    );
    assert_eq!(both.titles("dev", "zq").await, Vec::<String>::new());
    // After an emoji of two UTF-16 units, the offsets still mark the word.
    let answer = both.search("dev", "i checked", 10).await;
    let snippet = answer.results[0].snippet.clone().unwrap();
    assert_eq!((snippet.start, snippet.end), (28, 37));
    assert_eq!(marked(&snippet), "I checked");
}

#[tokio::test]
async fn the_total_counts_every_match_whatever_the_limit() {
    let both = Both::new();
    let mut changes = ChangeSet::default();
    for n in 1..=30 {
        let c = conv(n, "dev", &format!("Topic {n}"), i64::from(n));
        if n % 2 == 0 {
            changes
                .messages
                .push(said(&c, n, Role::User, "about the budget"));
        } else {
            changes
                .conversations
                .push(conv(100 + n, "dev", "Budget", 0));
        }
        changes.conversations.push(c);
    }
    both.commit(changes).await;
    let answer = both.search("dev", "budget", 5).await;
    assert_eq!((answer.results.len(), answer.total), (5, 30));
    // Titles first, then the newest activity.
    assert!(answer.results.iter().all(|h| h.title == "Budget"));
    let all = both.search("dev", "budget", 100).await;
    assert_eq!((all.results.len(), all.total), (30, 30));
    assert_eq!(all.results[15].title, "Topic 30");
    assert_eq!(both.search("dev", "budget", 0).await.results.len(), 1);
    assert_eq!(both.search("dev", "budget", 4000).await.results.len(), 30);
}

#[tokio::test]
async fn hostile_text_is_plain_text_never_a_syntax_nor_an_error() {
    let (both, _) = world().await;
    let odd = conv(9, "dev", "Odd", 1);
    let text = r#"say "quoted" a* AND b, NEAR(x y) col:val 100% -minus ^start (paren) O'Brien"#;
    both.commit(ChangeSet {
        messages: vec![said(&odd, 9, Role::User, text)],
        conversations: vec![odd],
        ..Default::default()
    })
    .await;
    for typed in [
        r#""quoted""#,
        "a*",
        "NEAR(x",
        "col:val",
        "100%",
        "-minus",
        "^start",
        "(paren)",
        "O'Brien",
        "AND",
        "x y)",
    ] {
        assert_eq!(both.titles("dev", typed).await, ["Odd"], "{typed}");
    }
    let long = "worktree ".repeat(400);
    for typed in [
        "*",
        "wor*",
        "\"",
        "\"\"\"\"",
        "NOT worktree",
        "worktree OR checkout",
        "{worktree}",
        "text : worktree",
        "wor%",
        "w_rktree",
        "'; DROP TABLE messages; --",
        "\\",
        "a\0b",
        "\u{202E}tree",
        "🚀🚀🚀",
        "👨‍👩‍👧",
        long.as_str(),
    ] {
        // Whatever it finds, it is what plain matching finds, and nothing fails.
        both.search("dev", typed, 10).await;
    }
    assert_eq!(
        both.titles("dev", "worktree OR checkout").await,
        Vec::<String>::new()
    );
    assert_eq!(both.titles("dev", "wor*").await, Vec::<String>::new());
    assert_eq!(both.titles("dev", "worktree").await.len(), 2);
}

#[tokio::test]
async fn the_list_s_rules_decide_what_is_found() {
    let (both, all) = world().await;
    let prepush = &all[0];
    // Pending deletion: hidden; restored: found again, with its messages.
    for store in [&both.sqlite as &dyn Store, &both.memory] {
        store.mark_deleted(&prepush.id, Timestamp(9)).await.unwrap();
    }
    assert_eq!(both.titles("dev", "checkout").await, Vec::<String>::new());
    for store in [&both.sqlite as &dyn Store, &both.memory] {
        store.unmark_deleted(&prepush.id).await.unwrap();
    }
    assert_eq!(both.titles("dev", "checkout").await, ["Prepush rules"]);

    // An automation's hidden run is in no list, so in no search.
    let mut hidden = conv(7, "dev", "Nightly checkout note", 5);
    hidden.automation =
        serde_json::from_value(serde_json::json!({ "plugin": "dashboard", "key": "note" })).ok();
    assert!(hidden.automation.is_some());
    both.commit(ChangeSet {
        messages: vec![said(&hidden, 7, Role::Assistant, "checkout done")],
        conversations: vec![hidden],
        ..Default::default()
    })
    .await;
    assert_eq!(both.titles("dev", "checkout").await, ["Prepush rules"]);

    // Moved to another workspace: found there, with the messages it already had.
    let mut moved = all[1].clone();
    moved.workspace = Some(slug("ops"));
    both.commit(ChangeSet {
        conversations: vec![moved],
        ..Default::default()
    })
    .await;
    assert_eq!(both.titles("dev", "recette").await, Vec::<String>::new());
    assert_eq!(both.titles("ops", "recette").await, ["Crème brûlée"]);
}

#[tokio::test]
async fn the_index_follows_edits_removals_and_compaction() {
    let (both, all) = world().await;
    let prepush = all[0].clone();
    // The same message saved with other words: the old ones are no longer found.
    let edited = said(&prepush, 2, Role::Assistant, "Only the feature branch.");
    both.commit(ChangeSet {
        messages: vec![edited.clone()],
        ..Default::default()
    })
    .await;
    assert_eq!(
        both.titles("dev", "main worktree").await,
        Vec::<String>::new()
    );
    assert_eq!(
        both.titles("dev", "feature branch").await,
        ["Prepush rules"]
    );
    // Saved again unchanged, then stopped (its blocks emptied).
    both.commit(ChangeSet {
        messages: vec![edited.clone()],
        ..Default::default()
    })
    .await;
    assert_eq!(
        both.titles("dev", "feature branch").await,
        ["Prepush rules"]
    );
    let mut stopped = edited;
    stopped.status = MessageStatus::Stopped;
    stopped.blocks.clear();
    both.commit(ChangeSet {
        messages: vec![stopped],
        ..Default::default()
    })
    .await;
    assert_eq!(
        both.titles("dev", "feature branch").await,
        Vec::<String>::new()
    );

    // A queued message read: removed, and saved again under a new id in the same set.
    let first = said(&prepush, 1, Role::User, "");
    both.commit(ChangeSet {
        messages_removed: vec![(prepush.id.clone(), first.id.clone())],
        messages: vec![said(&prepush, 20, Role::User, "Run it from the checkout.")],
        ..Default::default()
    })
    .await;
    assert_eq!(both.titles("dev", "push from").await, Vec::<String>::new());
    assert_eq!(both.titles("dev", "run checkout").await, ["Prepush rules"]);

    // A compaction changes the header alone: every message is still found.
    let mut compacted = prepush.clone();
    compacted.compactions.push(Compaction {
        up_to: MessageId::parse(&format!("m_{:026}", 20)).unwrap(),
        by: CompactedBy::Papote,
        summary: Some("They talked about zebras.".into()),
        model: "demo/demo".into(),
        tokens_before: None,
        cost_micros: 0,
        at: Timestamp(60),
    });
    compacted.updated_at = Timestamp(60);
    both.commit(ChangeSet {
        conversations: vec![compacted],
        ..Default::default()
    })
    .await;
    let answer = both.search("dev", "run checkout", 10).await;
    assert_eq!(answer.results[0].last_activity, Timestamp(60));
    assert_eq!(both.titles("dev", "zebras").await, Vec::<String>::new());
}

#[tokio::test]
async fn a_purge_takes_the_conversation_out_of_the_index() {
    let (both, all) = world().await;
    let rows = |store: &SqliteStore| {
        let conn = store.conn.lock().unwrap();
        let count = |table: &str| -> i64 {
            conn.query_row(&format!("SELECT count(*) FROM {table}"), [], |r| r.get(0))
                .unwrap()
        };
        (
            count("search_fts"),
            count("search_messages"),
            count("search_conversations"),
        )
    };
    assert_eq!(rows(&both.sqlite), (6, 6, 4));
    both.sqlite
        .mark_deleted(&all[0].id, Timestamp(9))
        .await
        .unwrap();
    both.sqlite.purge_conversation(&all[0].id).await.unwrap();
    assert_eq!(rows(&both.sqlite), (4, 4, 3));
    let query = SearchQuery::parse("worktree").unwrap();
    let answer = both
        .sqlite
        .search_conversations(&slug("dev"), &query, 10)
        .await
        .unwrap();
    assert_eq!(answer.total, 1);
    // Its number is never given again: a new conversation cannot inherit a row.
    let later = conv(8, "dev", "Later", 1);
    both.sqlite
        .commit(ChangeSet {
            messages: vec![said(&later, 30, Role::User, "fresh words")],
            conversations: vec![later],
            ..Default::default()
        })
        .await
        .unwrap();
    let conn = both.sqlite.conn.lock().unwrap();
    let number: i64 = conn
        .query_row("SELECT max(number) FROM search_conversations", [], |r| {
            r.get(0)
        })
        .unwrap();
    assert_eq!(number, 5);
}

#[tokio::test]
async fn short_words_read_only_so_much_text() {
    let (both, _) = world().await;
    let search = |budget: usize| {
        let mut conn = both.sqlite.conn.lock().unwrap();
        let query = SearchQuery::parse("b,").unwrap();
        find::search_within(&mut conn, "dev", &query, 10, budget).unwrap()
    };
    // `b,` is in the last message of the second newest conversation only.
    assert_eq!(search(find::SCAN_MAX_BYTES).total, 1);
    // With nothing left to read after the newest conversation, it is not reached.
    assert_eq!(search(10).total, 0);
}

#[tokio::test]
async fn a_file_is_searched_on_a_connection_of_its_own() {
    let dir = tempfile::tempdir().unwrap();
    let store = SqliteStore::open(&dir.path().join("papote.db")).unwrap();
    // It gives up on a lock soon: the next keystroke asks again.
    let reader = store.reader.clone().unwrap();
    let waits: i64 = reader
        .lock()
        .unwrap()
        .pragma_query_value(None, "busy_timeout", |r| r.get(0))
        .unwrap();
    assert_eq!(waits, 200);
    let c = conv(1, "dev", "Notes", 1);
    store
        .commit(ChangeSet {
            messages: vec![said(&c, 1, Role::User, "the quarterly budget")],
            conversations: vec![c],
            ..Default::default()
        })
        .await
        .unwrap();
    // While the store's connection is held (a write under way), the search still answers,
    // and it sees what was committed before.
    let (held, hold) = std::sync::mpsc::channel::<()>();
    let (locked, is_locked) = std::sync::mpsc::channel::<()>();
    let conn = store.conn.clone();
    let holder = std::thread::spawn(move || {
        let _guard = conn.lock().unwrap();
        locked.send(()).unwrap();
        hold.recv().ok();
    });
    is_locked.recv().unwrap();
    let query = SearchQuery::parse("budget").unwrap();
    let answer = store
        .search_conversations(&slug("dev"), &query, 10)
        .await
        .unwrap();
    assert_eq!(answer.total, 1);
    held.send(()).unwrap();
    holder.join().unwrap();
}
