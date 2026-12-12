use super::*;
use crate::Catalog;
use crate::requests::native;
use papote_core::fakes::{FakeClock, RecordingSink};
use papote_core::ids::{ConversationId, WorkspaceSlug};
use papote_core::process_owners::PROCESSES_OWNERS;
use serde_json::json;

fn host() -> Host {
    Host::new(
        Catalog::default(),
        Arc::new(RecordingSink::default()),
        "0.0.0-test",
    )
}

fn native_of(host: &Host) -> crate::requests::PlainRequests {
    let ws = WorkspaceSlug::parse("main").expect("a slug");
    let plugin = papote_core::plugin::names::PluginId::parse("native").expect("an id");
    crate::requests::plain_requests(native(
        Arc::new(|| Some(json!({}))),
        Arc::new(|_, _| Box::pin(async { Ok(json!({})) })),
        owners_now(Arc::downgrade(&host.inner)),
        crate::requests_secret::NativeSecrets::none(ws.clone(), plugin.clone()),
        crate::requests_conversation::ConversationAccess::refusing(ws, plugin),
    ))
}

#[tokio::test]
async fn a_native_plugin_is_answered_what_the_servers_reader_gives() {
    let host = host();
    let requests = native_of(&host);
    // Unbound: no row.
    let answer = requests(PROCESSES_OWNERS.into(), json!({})).await;
    assert_eq!(answer, Ok(json!({ "processes": [] })));

    let owners = ProcessOwners::new(Arc::new(FakeClock::default()));
    let conversation = ConversationId::parse("c_01ARZ3NDEKTSV4RRFFQ69G5FAV").expect("an id");
    let owner = ProcessOwner::Conversation {
        id: conversation,
        workspace: None,
        title: None,
    };
    let row = owners.register(Some(4242), owner);
    // The server's reader describes the conversation from its store.
    let read: ProcessOwnersNow = {
        let owners = owners.clone();
        Arc::new(move || {
            let mut rows = owners.snapshot();
            for row in &mut rows {
                let ws = WorkspaceSlug::parse("papote").ok();
                row.owner.describe(ws, Some("Review step 2".into()));
            }
            Box::pin(async move { rows })
        })
    };
    host.set_process_owners(owners.clone(), read);
    let answer = requests(PROCESSES_OWNERS.into(), json!({})).await;
    let since = owners.snapshot()[0].since.0;
    assert_eq!(
        answer,
        Ok(json!({ "processes": [{
            "pid": 4242,
            "owner": {
                "kind": "conversation",
                "id": "c_01ARZ3NDEKTSV4RRFFQ69G5FAV",
                "workspace": "papote",
                "title": "Review step 2"
            },
            "since": since
        }] }))
    );
    // The host registers its own processes in the same registry.
    let plugin = papote_core::plugin::names::PluginId::parse("git").expect("an id");
    let owner = ProcessOwner::Plugin {
        id: plugin,
        workspace: None,
    };
    let runner = host.inner.register_process(Some(7), owner);
    assert_eq!(owners.snapshot().len(), 2);
    drop((row, runner));
    assert!(owners.snapshot().is_empty());
}

#[tokio::test]
async fn a_host_gone_is_refused() {
    let requests = native_of(&host());
    let answer = requests(PROCESSES_OWNERS.into(), json!({})).await;
    assert!(matches!(answer, Err((REFUSED, _))), "{answer:?}");
}
