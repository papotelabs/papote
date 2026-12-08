use super::*;
use crate::history::Proc;
use crate::kind::Kind;
use crate::owners::Owned;
use std::sync::Arc;

const T0: u64 = 1_800_000_000;

fn owned(owner: Value, inherited: bool) -> Option<Owned> {
    Some(Owned {
        owner: Arc::new(owner),
        inherited,
    })
}

fn conv(id: &str, title: &str) -> Value {
    json!({ "kind": "conversation", "id": id, "workspace": "dev", "title": title })
}

fn proc(pid: u32, owner: Option<Owned>, rss: u64) -> Proc {
    Proc {
        pid,
        parent: Some(1),
        depth: 1,
        name: "claude.exe".into(),
        exe: None,
        cmd: Vec::new(),
        start: 100,
        kind: Kind::Agent,
        cpu: 0.0,
        rss,
        owner,
        folder: None,
    }
}

fn snap(at: u64, procs: Vec<Proc>) -> Snapshot {
    Snapshot { at, procs }
}

#[test]
fn each_conversation_sums_its_processes_most_memory_first() {
    let s = snap(
        T0,
        vec![
            proc(2, owned(conv("c_a", "Small"), false), 100),
            proc(3, owned(conv("c_b", "Big"), false), 500),
            proc(4, owned(conv("c_b", "Big"), true), 300),
            proc(5, None, 9_000),
            proc(
                6,
                owned(
                    json!({ "kind": "plugin", "id": "rust", "workspace": "dev" }),
                    false,
                ),
                9_000,
            ),
        ],
    );
    let v = by_conversation(&s, &History::default(), Range::Hour);
    assert_eq!(
        v,
        json!([
            { "id": "c_b", "title": "Big", "workspace": "dev", "processes": 2, "memoryNow": 800, "memoryPeak": 800 },
            { "id": "c_a", "title": "Small", "workspace": "dev", "processes": 1, "memoryNow": 100, "memoryPeak": 100 },
        ])
    );
}

#[test]
fn a_compaction_counts_with_its_conversation_whose_title_wins() {
    let compaction =
        json!({ "kind": "compaction", "conversation": "c_a", "workspace": null, "title": null });
    let s = snap(
        T0,
        vec![
            proc(7, owned(compaction, false), 200),
            proc(2, owned(conv("c_a", "Named"), false), 100),
        ],
    );
    let v = by_conversation(&s, &History::default(), Range::Hour);
    assert_eq!(v[0]["processes"], 2);
    assert_eq!(v[0]["memoryNow"], 300);
    assert_eq!(v[0]["title"], "Named");
}

#[test]
fn the_peak_is_the_largest_sum_over_the_range() {
    let mut history = History::default();
    let at = |t: u64, rss: u64| {
        snap(
            t,
            vec![
                proc(2, owned(conv("c_a", "A"), false), rss),
                proc(3, owned(conv("c_a", "A"), true), rss),
            ],
        )
    };
    history.record(&at(T0 - 7200, 5_000), |_| true, 86_400);
    history.record(&at(T0 - 600, 700), |_| true, 86_400);
    let now = at(T0, 200);
    history.record(&now, |_| true, 86_400);
    let hour = by_conversation(&now, &history, Range::Hour);
    assert_eq!(hour[0]["memoryNow"], 400);
    assert_eq!(
        hour[0]["memoryPeak"], 1_400,
        "two processes of 700, ten minutes ago"
    );
    let day = by_conversation(&now, &history, Range::Day);
    assert_eq!(
        day[0]["memoryPeak"], 10_000,
        "the peak two hours ago is in the day"
    );
}

#[test]
fn no_owner_no_row() {
    let s = snap(T0, vec![proc(2, None, 100)]);
    assert_eq!(
        by_conversation(&s, &History::default(), Range::Hour),
        json!([])
    );
}
