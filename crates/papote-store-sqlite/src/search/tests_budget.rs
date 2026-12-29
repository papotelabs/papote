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
    let whole = search(&store, "ab", find::SCAN_MAX_BYTES);
    assert_eq!((whole.total, whole.partial), (2, false));
    // Reading the newer one's matching row spends it all: the older one is not reached, and the
    // answer says its total may be short.
    let answer = search(&store, "ab", "ab here".len());
    assert_eq!((answer.total, answer.partial), (1, true));
    // Its excerpt reads nothing more and still shows the match found.
    assert_eq!(excerpt(&answer, 0), Some("ab here"));
}

#[tokio::test]
async fn an_answer_is_partial_only_while_an_untitled_match_may_be_unread() {
    let newer = conv(1, "dev", "Newer", 30);
    let older = conv(2, "dev", "Older", 20);
    // Its title matches `ab`: leaving its rows unread hides no hit.
    let titled = conv(3, "dev", "Lab notes", 10);
    let messages = vec![
        said(&newer, 1, Role::User, "cd one"),
        said(&newer, 2, Role::User, "cd two"),
        said(&older, 3, Role::User, "cd four"),
        said(&titled, 4, Role::User, "cd three"),
    ];
    let store = store_of(vec![newer, older, titled], messages).await;
    let partial = |budget: usize| {
        let answer = search(&store, "ab", budget);
        assert_eq!(answer.total, 1, "{budget}");
        answer.partial
    };
    // Stopped inside a conversation, then before one.
    assert!(partial(6));
    assert!(partial(12));
    // Spent exactly on the last row of the last conversation its title does not match.
    assert!(!partial(19));
    assert!(!partial(find::SCAN_MAX_BYTES));
    // A search through the index reads within no budget and is never partial.
    assert!(!search(&store, "lab", 0).partial);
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
