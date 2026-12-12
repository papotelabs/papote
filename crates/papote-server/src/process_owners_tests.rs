// Test setup panics on a broken fixture: that is a failing test.
#![allow(clippy::unwrap_used)]

use super::*;
use papote_core::conversation::Conversation;
use papote_core::fakes::FakeClock;
use papote_core::process_owners::ProcessOwner;
use papote_core::store::ChangeSet;
use papote_store_sqlite::SqliteStore;
use serde_json::json;

const SAVED: &str = "c_01HZX3K9Q4M7T2B8C5D6E7F8G9";
const UNKNOWN: &str = "c_01ARZ3NDEKTSV4RRFFQ69G5FAV";

fn saved() -> Conversation {
    serde_json::from_value(json!({
        "id": SAVED, "workspace": null, "title": "Review step 2",
        "state": "your-turn", "provider": "claude-code", "model": "m", "costMicros": 0,
        "createdAt": 1, "updatedAt": 1,
    }))
    .unwrap()
}

fn of(id: &str) -> ProcessOwner {
    ProcessOwner::Conversation {
        id: ConversationId::parse(id).unwrap(),
        workspace: None,
        title: None,
    }
}

#[tokio::test]
async fn a_conversations_process_is_given_its_title_from_the_store() {
    let store = Arc::new(SqliteStore::open_in_memory().unwrap());
    let changes = ChangeSet {
        conversations: vec![saved()],
        ..ChangeSet::default()
    };
    store.commit(changes).await.unwrap();
    let owners = ProcessOwners::new(Arc::new(FakeClock::default()));
    let _segment = owners.register(Some(10), of(SAVED));
    let compaction = ProcessOwner::Compaction {
        conversation: ConversationId::parse(SAVED).unwrap(),
        workspace: None,
        title: None,
    };
    let _compaction = owners.register(Some(11), compaction);
    let _gone = owners.register(Some(12), of(UNKNOWN));
    let _browser = owners.register(Some(13), ProcessOwner::Browser);

    let rows = described(owners, store)().await;
    let owners: Vec<serde_json::Value> = rows
        .iter()
        .map(|r| serde_json::to_value(&r.owner).unwrap())
        .collect();
    assert_eq!(
        owners,
        [
            json!({ "kind": "conversation", "id": SAVED, "workspace": null,
                    "title": "Review step 2" }),
            json!({ "kind": "compaction", "conversation": SAVED, "workspace": null,
                    "title": "Review step 2" }),
            json!({ "kind": "conversation", "id": UNKNOWN, "workspace": null, "title": null }),
            json!({ "kind": "browser" }),
        ]
    );
}
