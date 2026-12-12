use super::*;
use crate::fakes::FakeClock;
use serde_json::json;

fn conv() -> ConversationId {
    ConversationId::parse("c_01ARZ3NDEKTSV4RRFFQ69G5FAV").expect("a conversation id")
}

fn plugin(id: &str, ws: &str) -> ProcessOwner {
    ProcessOwner::Plugin {
        id: PluginId::parse(id).expect("a plugin id"),
        workspace: Some(WorkspaceSlug::parse(ws).expect("a slug")),
    }
}

#[test]
fn a_registered_process_is_in_the_snapshot_until_its_guard_drops() {
    let owners = ProcessOwners::new(Arc::new(FakeClock::default()));
    let browser = owners.register(Some(40), ProcessOwner::Browser);
    let runner = owners.register(Some(41), plugin("git", "main"));
    let rows = owners.snapshot();
    assert_eq!(
        rows.iter().map(|r| (r.pid, &r.owner)).collect::<Vec<_>>(),
        [(40, &ProcessOwner::Browser), (41, &plugin("git", "main"))]
    );
    assert!(
        rows[0].since < rows[1].since,
        "oldest first, stamped by the clock"
    );
    drop(browser);
    let pids: Vec<u32> = owners.snapshot().iter().map(|r| r.pid).collect();
    assert_eq!(pids, [41]);
    drop(runner);
    assert!(owners.snapshot().is_empty());
}

#[test]
fn no_pid_and_a_detached_registry_record_nothing() {
    let owners = ProcessOwners::new(Arc::new(FakeClock::default()));
    let _gone = owners.register(None, ProcessOwner::ServerChild);
    assert!(owners.snapshot().is_empty());
    let detached = ProcessOwners::detached();
    let _kept = detached.register(Some(7), ProcessOwner::Browser);
    assert!(detached.snapshot().is_empty());
}

#[test]
fn a_reused_pid_shows_its_newest_owner_and_the_old_guard_leaves_it() {
    let owners = ProcessOwners::new(Arc::new(FakeClock::default()));
    let old = owners.register(Some(9), ProcessOwner::Browser);
    let new = owners.register(Some(9), plugin("git", "main"));
    let rows = owners.snapshot();
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].owner, plugin("git", "main"));
    drop(old);
    assert_eq!(owners.snapshot().len(), 1, "the newer row stays");
    drop(new);
    assert!(owners.snapshot().is_empty());
}

#[test]
fn a_guard_outliving_its_registry_drops_quietly() {
    let owners = ProcessOwners::new(Arc::new(FakeClock::default()));
    let guard = owners.register(Some(1), ProcessOwner::Browser);
    drop(owners);
    drop(guard);
}

#[test]
fn a_conversation_owner_is_described_by_the_server() {
    let mut owner = ProcessOwner::Conversation {
        id: conv(),
        workspace: None,
        title: None,
    };
    assert_eq!(owner.conversation(), Some(&conv()));
    let ws = WorkspaceSlug::parse("papote").ok();
    owner.describe(ws.clone(), Some("Review step 2".into()));
    let mut terminal = ProcessOwner::Terminal {
        session: TerminalSessionId::parse("t_01ARZ3NDEKTSV4RRFFQ69G5FAV").expect("an id"),
        conversation: Some(conv()),
        workspace: ws,
    };
    let before = terminal.clone();
    terminal.describe(None, Some("ignored".into()));
    assert_eq!(
        terminal, before,
        "only conversation and compaction owners are described"
    );
    assert_eq!(terminal.conversation(), None);
    let answer = ProcessOwnersAnswer {
        processes: vec![OwnedProcess {
            pid: 1234,
            owner,
            since: Timestamp(1_767_225_600_000),
        }],
    };
    assert_eq!(
        serde_json::to_value(&answer).expect("serialised"),
        json!({ "processes": [{
            "pid": 1234,
            "owner": {
                "kind": "conversation",
                "id": "c_01ARZ3NDEKTSV4RRFFQ69G5FAV",
                "workspace": "papote",
                "title": "Review step 2"
            },
            "since": 1_767_225_600_000_i64
        }] })
    );
}

#[test]
fn each_owner_serialises_with_its_kind() {
    let kinds: Vec<serde_json::Value> = [
        ProcessOwner::Browser,
        ProcessOwner::ServerChild,
        plugin("monitor", "main"),
        ProcessOwner::Compaction {
            conversation: conv(),
            workspace: None,
            title: None,
        },
    ]
    .iter()
    .map(|o| serde_json::to_value(o).expect("serialised"))
    .collect();
    assert_eq!(
        kinds,
        [
            json!({ "kind": "browser" }),
            json!({ "kind": "server-child" }),
            json!({ "kind": "plugin", "id": "monitor", "workspace": "main" }),
            json!({
                "kind": "compaction",
                "conversation": "c_01ARZ3NDEKTSV4RRFFQ69G5FAV",
                "workspace": null,
                "title": null
            }),
        ]
    );
}
