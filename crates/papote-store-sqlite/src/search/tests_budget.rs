//! What a search of short words alone may read ([`find::SCAN_MAX_BYTES`]): every text it reads
//! is charged, a matching row and an excerpt's alike.

use super::find;
use super::tests::{conv, said};
use crate::SqliteStore;
use papote_core::conversation::Conversation;
use papote_core::conversation_search::{ConversationSearchAnswer, SearchQuery};
use papote_core::message::{Message, Role};
use papote_core::store::{ChangeSet, Store};

async fn store_of(conversations: Vec<Conversation>, messages: Vec<Message>) -> SqliteStore {
    let store = SqliteStore::open_in_memory().unwrap();
    store
        .commit(ChangeSet {
            conversations,
            messages,
            ..Default::default()
        })
        .await
        .unwrap();
    store
}

fn search(store: &SqliteStore, typed: &str, budget: usize) -> ConversationSearchAnswer {
    let mut conn = store.conn.lock().unwrap();
    let query = SearchQuery::parse(typed).unwrap();
    find::search_within(&mut conn, "dev", &query, 10, budget).unwrap()
}

fn excerpt(answer: &ConversationSearchAnswer, at: usize) -> Option<&str> {
    answer
        .results
        .get(at)?
        .snippet
        .as_ref()
        .map(|s| s.text.as_str())
}

#[tokio::test]
async fn a_matching_row_is_charged_like_any_other() {
    let newer = conv(1, "dev", "Newer", 20);
    let older = conv(2, "dev", "Older", 10);
    let messages = vec![
        said(&newer, 1, Role::User, "ab here"),
        said(&older, 2, Role::User, "ab there"),
    ];
    let store = store_of(vec![newer, older], messages).await;
    assert_eq!(search(&store, "ab", find::SCAN_MAX_BYTES).total, 2);
    // Reading the newer one's matching row spends it all: the older one is not reached.
    let answer = search(&store, "ab", "ab here".len());
    assert_eq!(answer.total, 1);
    // Its excerpt reads nothing more and still shows the match found.
    assert_eq!(excerpt(&answer, 0), Some("ab here"));
}

#[tokio::test]
async fn an_excerpt_reads_within_what_is_left_then_shows_the_match_found() {
    let c = conv(1, "dev", "Notes", 10);
    // Written newest first: the older message is the index's last row, the one the scan reads
    // first, while the excerpt looks for the newest message.
    let messages = vec![
        said(&c, 2, Role::User, "ab newest"),
        said(&c, 1, Role::User, "ab oldest"),
    ];
    let store = store_of(vec![c], messages).await;
    let answer = search(&store, "ab", find::SCAN_MAX_BYTES);
    assert_eq!(excerpt(&answer, 0), Some("ab newest"));
    // Only what the scan spends: the excerpt is of the message the scan found.
    let answer = search(&store, "ab", "ab oldest".len());
    assert_eq!(answer.total, 1);
    assert_eq!(excerpt(&answer, 0), Some("ab oldest"));
    // A little more: the newest is read, and charged, within it.
    let answer = search(&store, "ab", "ab oldest".len() + "ab newest".len());
    assert_eq!(excerpt(&answer, 0), Some("ab newest"));
}
