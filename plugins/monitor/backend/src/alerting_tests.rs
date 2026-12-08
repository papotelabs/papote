use super::*;
use crate::config::GB;
use crate::history::Proc;
use crate::kind::Kind;

const T0: u64 = 1_800_000_000;

fn proc(pid: u32, kind: Kind, rss: u64) -> Proc {
    Proc {
        pid,
        parent: (pid != 1).then_some(1),
        depth: usize::from(pid != 1),
        name: if pid == 1 {
            "papote-server.exe".into()
        } else {
            "rust-analyzer.exe".into()
        },
        exe: None,
        cmd: Vec::new(),
        start: 100,
        kind,
        cpu: 3.0,
        rss,
        owner: None,
        folder: None,
    }
}

fn state() -> State {
    let mut st = State::default();
    st.context.memory = 32 * GB;
    st.workspace = Some("dev".into());
    st
}

/// Records a sample of the server (1 GB) and a language server of `lsp` bytes at `at`, then
/// runs what the sampler runs after it; the lines it would write, parsed.
fn sample(st: &mut State, at: u64, lsp: u64) -> Vec<Value> {
    let snap = Snapshot {
        at,
        procs: vec![proc(1, Kind::Server, GB), proc(2, Kind::Lsp, lsp)],
    };
    st.history.record(&snap, |_| true, 86_400);
    st.snapshot = snap;
    after_sample(st)
        .iter()
        .map(|l| serde_json::from_str(l).unwrap())
        .collect()
}

fn methods(lines: &[Value]) -> Vec<&str> {
    lines
        .iter()
        .map(|l| l["method"].as_str().unwrap())
        .collect()
}

#[test]
fn the_first_sample_writes_every_status_item_then_only_changes() {
    let mut st = state();
    let first = sample(&mut st, T0, GB);
    assert_eq!(methods(&first), ["status.changed"; 3]);
    assert_eq!(first[0]["params"]["id"], "usage");
    assert_eq!(first[0]["params"]["value"]["text"], "2.0 GB · CPU 6%");
    assert!(sample(&mut st, T0 + 10, GB).is_empty(), "nothing changed");
    let grew = sample(&mut st, T0 + 20, 2 * GB);
    assert_eq!(
        methods(&grew),
        ["status.changed", "status.changed"],
        "usage and memory; alert is empty"
    );
}

#[test]
fn an_alert_sends_one_notice_and_turns_the_item_amber() {
    let mut st = state();
    let mut notices = Vec::new();
    let mut last = Vec::new();
    for t in (0..=300).step_by(10) {
        let lines = sample(&mut st, T0 + t, 8 * GB);
        notices.extend(lines.iter().filter(|l| l["method"] == "notice").cloned());
        if !lines.is_empty() {
            last = lines;
        }
    }
    assert_eq!(notices.len(), 1, "once, never while it holds");
    let n = &notices[0]["params"];
    assert_eq!(n["title"], "Papote is using 9.0 GB, 28% of memory");
    assert!(
        n["body"]
            .as_str()
            .unwrap()
            .starts_with("rust-analyzer.exe (PID 2, language server) holds 8.0 GB.")
    );
    let usage = last
        .iter()
        .find(|l| l["method"] == "status.changed" && l["params"]["id"] == "usage")
        .unwrap();
    assert_eq!(usage["params"]["value"]["tone"], "warning");
    assert_eq!(
        usage["params"]["value"]["link"],
        "/w/dev/monitor/processes/2?filter=pid:2"
    );
    assert_eq!(status(&st, "alert")["text"], "9.0 GB · CPU 6%");
}

#[test]
fn notify_off_sends_none_but_the_item_still_turns_amber() {
    let mut st = state();
    st.config.alerts.notify = false;
    let mut all = Vec::new();
    for t in (0..=90).step_by(10) {
        all.extend(sample(&mut st, T0 + t, 8 * GB));
    }
    assert!(!methods(&all).contains(&"notice"));
    assert_eq!(status(&st, "usage")["tone"], "warning");
}

#[test]
fn notices_starting_together_go_out_apart() {
    let mut st = state();
    st.config.alerts.process = true;
    st.config.alerts.process_gb = 4;
    let mut sent = Vec::new();
    for t in (0..=80).step_by(2) {
        for l in sample(&mut st, T0 + t, 8 * GB) {
            if l["method"] == "notice" {
                sent.push((t, l["params"]["title"].as_str().unwrap().to_owned()));
            }
        }
    }
    assert_eq!(sent.len(), 2, "{sent:?}");
    assert_eq!(sent[0].0, 0, "the process alert at once");
    assert!(sent[1].0 >= 60, "memory after its minute");
    assert!(sent[1].0 - sent[0].0 >= NOTICE_GAP);
    // Both at the same moment: the second waits the gap.
    let mut st = state();
    st.outgoing.notices.push_back(("a".into(), "1".into()));
    st.outgoing.notices.push_back(("b".into(), "2".into()));
    assert_eq!(notices_at(&mut st, T0), 1);
    assert_eq!(notices_at(&mut st, T0 + 5), 0, "within the core's 5 s");
    assert_eq!(notices_at(&mut st, T0 + NOTICE_GAP), 1);
    assert_eq!(
        notices_at(&mut st, T0 + 2 * NOTICE_GAP),
        0,
        "the queue is empty"
    );
}

#[test]
fn the_disk_alert_follows_a_measurement() {
    use crate::disk::{Measurement, Places, Volume};
    let mut st = state();
    st.snapshot.at = T0;
    st.disk.record(Measurement {
        at: T0,
        took_ms: 1,
        places: Places {
            data_folder: "D".into(),
            source: crate::places::Source::CommandLine,
            log_folder: None,
            workspaces: Vec::new(),
        },
        found: true,
        parts: Default::default(),
        workspaces: Vec::new(),
        volume: Some(Volume {
            mount: "C:\\".into(),
            total: 500 * GB,
            free: 10 * GB,
        }),
        items: Vec::new(),
        unreadable: 0,
    });
    after_measurement(&mut st);
    let out = lines(&mut st, T0);
    let notice = out.iter().find(|l| l.contains("\"notice\"")).unwrap();
    assert!(notice.contains("Only 10 GB free on C:"));
    assert_eq!(report(&st)["active"][0]["id"], "disk");
    assert_eq!(report(&st)["active"][0]["culprit"], Value::Null);
}

#[test]
fn the_report_gives_the_thresholds_the_alerts_and_the_events() {
    let mut st = state();
    for t in (0..=60).step_by(10) {
        sample(&mut st, T0 + t, 8 * GB);
    }
    let r = report(&st);
    assert_eq!(
        r["settings"],
        json!({
            "notify": true,
            "memory": { "on": true, "percent": 25, "minutes": 1, "bytes": 8 * GB },
            "cpu": { "on": true, "percent": 80, "minutes": 2 },
            "disk": { "on": true, "freeGb": 20, "bytes": 20 * GB },
            "process": { "on": false, "gb": 4, "bytes": 4 * GB },
        })
    );
    let a = &r["active"][0];
    assert_eq!(a["id"], "memory");
    assert_eq!(
        (a["since"].as_u64(), a["overSince"].as_u64()),
        (Some(T0 + 60), Some(T0))
    );
    assert_eq!(a["value"], (9 * GB) as f64);
    assert_eq!(a["bar"], (8 * GB) as f64);
    assert_eq!(a["notified"], true);
    assert_eq!(
        a["culprit"],
        json!({ "pid": 2, "startedAt": 100, "name": "rust-analyzer.exe", "kind": "lsp",
                "rssBytes": 8 * GB, "cpuPercent": 3.0 })
    );
    assert_eq!(
        r["events"],
        json!([{ "id": "memory", "state": "started", "at": T0 + 60 }])
    );
}

/// How many notices `lines` would write at `now`.
fn notices_at(st: &mut State, now: u64) -> usize {
    lines(st, now)
        .iter()
        .filter(|l| l.contains("\"method\":\"notice\""))
        .count()
}
