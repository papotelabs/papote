use super::*;
use serde_json::json;

/// Registered at 1,800,000,000 s.
const SINCE_MS: u64 = 1_800_000_000_000;
const STARTED: u64 = 1_800_000_000;

fn answer(rows: Value) -> Owners {
    Owners::parse(&json!({ "processes": rows })).unwrap()
}

fn conversation(pid: u32, id: &str, title: &str) -> Value {
    json!({ "pid": pid, "since": SINCE_MS, "owner": { "kind": "conversation", "id": id, "workspace": "dev", "title": title } })
}

/// The tree `server(1) → claude(2) → node(3) → cargo(4)`, `server → runner(5) → rust-analyzer(6)`,
/// with the rules' kinds, walked as the sampler walks it: a parent before its children.
fn walk(owners: &Owners) -> Vec<(u32, Kind, Option<Owned>)> {
    let tree = [
        (1, None, Kind::Server),
        (2, Some(1), Kind::Agent),
        (3, Some(2), Kind::Agent),
        (4, Some(3), Kind::Agent),
        (5, Some(1), Kind::Plugin),
        (6, Some(5), Kind::Lsp),
    ];
    let mut owned: HashMap<u32, Owned> = HashMap::new();
    let mut out = Vec::new();
    for (pid, parent, by_rules) in tree {
        let parent_owner = parent.and_then(|p| owned.get(&p));
        let (kind, owner) = owners.attribute(pid, STARTED, parent_owner, by_rules);
        if let Some(o) = &owner {
            owned.insert(pid, o.clone());
        }
        out.push((pid, kind, owner));
    }
    out
}

#[test]
fn a_row_names_its_process_and_what_it_starts_inherits_it() {
    let owners = answer(json!([conversation(2, "c_1", "Fix the runner")]));
    let rows = walk(&owners);
    let (_, _, server) = &rows[0];
    assert!(server.is_none(), "the server has no owner");
    for (pid, inherited) in [(2, false), (3, true), (4, true)] {
        let owner = rows[pid as usize - 1].2.as_ref().unwrap();
        assert_eq!(owner.conversation(), Some("c_1"));
        assert_eq!(owner.inherited, inherited, "pid {pid}");
    }
    assert!(
        rows[4].2.is_none() && rows[5].2.is_none(),
        "another branch keeps none"
    );
}

#[test]
fn a_descendant_with_its_own_row_has_its_own_owner() {
    let owners = answer(json!([
        conversation(2, "c_1", "One"),
        { "pid": 4, "since": SINCE_MS, "owner": { "kind": "terminal", "session": "t_1", "conversation": "c_1", "workspace": "dev" } },
    ]));
    let rows = walk(&owners);
    let cargo = rows[3].2.as_ref().unwrap();
    assert_eq!(cargo.owner["kind"], "terminal");
    assert!(!cargo.inherited);
    assert_eq!(rows[3].1, Kind::Terminal);
}

#[test]
fn the_owner_decides_the_kind_of_its_own_process_only() {
    let owners = answer(json!([
        { "pid": 5, "since": SINCE_MS, "owner": { "kind": "plugin", "id": "rust", "workspace": "dev" } },
        { "pid": 2, "since": SINCE_MS, "owner": { "kind": "browser" } },
    ]));
    let rows = walk(&owners);
    assert_eq!(rows[1].1, Kind::Other, "the browser's own process");
    assert_eq!(rows[2].1, Kind::Agent, "a child keeps the rules' kind");
    assert_eq!(rows[4].1, Kind::Plugin);
    assert_eq!(
        rows[5].1,
        Kind::Lsp,
        "a language server a runner starts stays one"
    );
    assert_eq!(rows[5].2.as_ref().unwrap().owner["id"], "rust");
}

#[test]
fn each_owner_kind_gives_its_kind() {
    let kind = |k: &str| kind_of(&json!({ "kind": k }));
    assert_eq!(kind("conversation"), Some(Kind::Agent));
    assert_eq!(kind("compaction"), Some(Kind::Agent));
    assert_eq!(kind("plugin"), Some(Kind::Plugin));
    assert_eq!(kind("terminal"), Some(Kind::Terminal));
    assert_eq!(kind("browser"), Some(Kind::Other));
    assert_eq!(kind("server-child"), None);
    assert_eq!(kind("something-new"), None);
}

#[test]
fn an_owner_without_a_kind_keeps_the_rules_kind() {
    let owners =
        answer(json!([{ "pid": 6, "since": SINCE_MS, "owner": { "kind": "server-child" } }]));
    assert_eq!(walk(&owners)[5].1, Kind::Lsp);
}

#[test]
fn a_reused_pid_is_not_the_registered_process() {
    let owners = answer(json!([conversation(7, "c_1", "Old")]));
    let later = STARTED + 60;
    let (kind, owner) = owners.attribute(7, later, None, Kind::Other);
    assert_eq!((kind, owner), (Kind::Other, None));
    // A start time read in whole seconds a little after the registration is still the process.
    let (kind, owner) = owners.attribute(7, STARTED + 1, None, Kind::Other);
    assert_eq!(kind, Kind::Agent);
    assert!(owner.is_some());
}

#[test]
fn a_row_whose_pid_is_not_in_the_tree_names_nothing() {
    let owners = answer(json!([conversation(99, "c_9", "Elsewhere")]));
    assert!(walk(&owners).iter().all(|(_, _, o)| o.is_none()));
}

#[test]
fn a_compaction_belongs_to_its_conversation() {
    let owned = Owned {
        owner: Arc::new(
            json!({ "kind": "compaction", "conversation": "c_1", "workspace": null, "title": null }),
        ),
        inherited: false,
    };
    assert_eq!(owned.conversation(), Some("c_1"));
    assert_eq!(owned.json()["inherited"], false);
    assert_eq!(owned.json()["conversation"], "c_1");
}

#[test]
fn malformed_rows_are_left_out_and_another_shape_is_none() {
    let owners = answer(json!([
        { "pid": "2", "owner": { "kind": "browser" } },
        { "pid": 3, "owner": "browser" },
        { "pid": 4, "owner": { "id": "x" } },
        { "pid": 5, "owner": { "kind": "browser" } },
    ]));
    assert_eq!(owners.by_pid.len(), 1);
    assert!(Owners::parse(&json!({ "rows": [] })).is_none());
    assert!(Owners::parse(&json!(null)).is_none());
}
