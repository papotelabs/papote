use super::*;
use crate::series::Range;

const DAY: u64 = 24 * 3600;
const T0: u64 = 1_800_000_000;

fn proc(pid: u32, start: u64, kind: Kind, cpu: f32, rss: u64) -> Proc {
    Proc {
        pid,
        parent: (kind != Kind::Server).then_some(1),
        depth: usize::from(kind != Kind::Server),
        name: format!("p{pid}"),
        exe: None,
        cmd: Vec::new(),
        start,
        kind,
        cpu,
        rss,
        owner: None,
        folder: None,
    }
}

fn snap(at: u64, procs: Vec<Proc>) -> Snapshot {
    Snapshot { at, procs }
}

#[test]
fn kinds_sum_their_processes_and_absent_kinds_read_zero() {
    let mut h = History::default();
    h.record(
        &snap(
            T0,
            vec![
                proc(1, 1, Kind::Server, 2.0, 100),
                proc(2, 1, Kind::Lsp, 10.0, 1000),
                proc(3, 1, Kind::Lsp, 5.0, 500),
            ],
        ),
        |_| true,
        DAY,
    );
    let lsp = h.kind(Kind::Lsp).and_then(|s| s.last()).unwrap();
    assert_eq!((lsp.cpu, lsp.rss), (15.0, 1500));
    let agent = h.kind(Kind::Agent).and_then(|s| s.last()).unwrap();
    assert_eq!((agent.cpu, agent.rss), (0.0, 0));
    let total = h.total().last().unwrap();
    assert_eq!((total.cpu, total.rss), (17.0, 1600));
}

#[test]
fn an_unticked_kind_is_left_out_of_the_total_but_never_the_server() {
    let mut h = History::default();
    h.record(
        &snap(
            T0,
            vec![
                proc(1, 1, Kind::Server, 1.0, 100),
                proc(2, 1, Kind::Terminal, 3.0, 50),
            ],
        ),
        |k| k != Kind::Terminal && k != Kind::Server,
        DAY,
    );
    assert_eq!(h.total().last().unwrap().rss, 100);
    // Its own line is still kept, so ticking it again shows its past.
    assert_eq!(h.kind(Kind::Terminal).unwrap().last().unwrap().rss, 50);
}

#[test]
fn a_reused_pid_is_another_process() {
    let mut h = History::default();
    h.record(
        &snap(T0, vec![proc(7, 10, Kind::Other, 0.0, 1)]),
        |_| true,
        DAY,
    );
    h.record(
        &snap(T0 + 2, vec![proc(7, 20, Kind::Other, 0.0, 2)]),
        |_| true,
        DAY,
    );
    assert_eq!(h.process((7, 10)).unwrap().series.last().unwrap().rss, 1);
    assert_eq!(h.process((7, 20)).unwrap().series.last().unwrap().rss, 2);
}

#[test]
fn an_ended_process_is_kept_while_its_history_lasts() {
    let mut h = History::default();
    h.record(
        &snap(T0, vec![proc(7, 1, Kind::Agent, 4.0, 9)]),
        |_| true,
        DAY,
    );
    h.record(&snap(T0 + 3600, vec![]), |_| true, DAY);
    let gone = h.process((7, 1)).unwrap();
    assert_eq!(gone.last_seen, T0);
    assert_eq!(gone.series.peaks(Range::Day, T0 + 3600).0, 9);
    h.record(&snap(T0 + 2 * DAY, vec![]), |_| true, DAY);
    assert!(h.process((7, 1)).is_none());
}

#[test]
fn ended_processes_are_capped_longest_gone_first() {
    let mut h = History::default();
    let extra = 5;
    for i in 0..(MAX_ENDED as u64 + extra) {
        let pid = u32::try_from(i).unwrap() + 100;
        h.record(
            &snap(T0 + i, vec![proc(pid, i, Kind::Other, 0.0, 1)]),
            |_| true,
            DAY,
        );
    }
    h.record(&snap(T0 + 1_000_000, vec![]), |_| true, 30 * DAY);
    assert_eq!(h.processes().count(), MAX_ENDED);
    assert!(
        h.process((100, 0)).is_none(),
        "the first to end is the first dropped"
    );
    let last = u32::try_from(MAX_ENDED as u64 + extra - 1).unwrap() + 100;
    assert!(h.process((last, MAX_ENDED as u64 + extra - 1)).is_some());
}

#[test]
fn clear_empties_everything() {
    let mut h = History::default();
    h.record(
        &snap(T0, vec![proc(1, 1, Kind::Server, 1.0, 1)]),
        |_| true,
        DAY,
    );
    h.clear();
    assert!(h.total().is_empty());
    assert_eq!(h.processes().count(), 0);
    assert!(h.kind(Kind::Server).unwrap().is_empty());
}
