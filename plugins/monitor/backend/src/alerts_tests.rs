use super::*;
use crate::config::{AlertSettings, GB};

const T0: u64 = 1_800_000_000;
const MEMORY: u64 = 32 * GB;

fn proc(pid: u32, kind: Kind, rss: u64, cpu: f32) -> Proc {
    Proc {
        pid,
        parent: (pid != 1).then_some(1),
        depth: usize::from(pid != 1),
        name: format!("p{pid}"),
        exe: None,
        cmd: Vec::new(),
        start: 100 + u64::from(pid),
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

/// The server at 1 GB and a language server at `lsp` bytes, `cpu` % for the latter.
fn tree(at: u64, lsp: u64, cpu: f32) -> Snapshot {
    snap(
        at,
        vec![proc(1, Kind::Server, GB, 1.0), proc(2, Kind::Lsp, lsp, cpu)],
    )
}

fn run(alerts: &mut Alerts, s: &AlertSettings, series: &[Snapshot]) -> Vec<(u64, Active)> {
    series
        .iter()
        .flat_map(|snap| {
            alerts
                .on_sample(snap, MEMORY, |_| true, s)
                .into_iter()
                .map(|a| (snap.at, a))
        })
        .collect()
}

fn every(from: u64, to: u64, step: u64) -> impl Iterator<Item = u64> {
    (from..=to).step_by(step as usize)
}

fn memory_only() -> AlertSettings {
    AlertSettings {
        cpu: false,
        ..AlertSettings::default()
    }
}

#[test]
fn memory_starts_once_held_for_its_minutes_and_names_the_biggest() {
    let s = memory_only();
    let mut a = Alerts::default();
    // 1 GB + 8 GB = 9 GB, above 25% of 32 GB (8 GB), from T0 on, every 10 s.
    let series: Vec<_> = every(T0, T0 + 120, 10)
        .map(|t| tree(t, 8 * GB, 0.0))
        .collect();
    let started = run(&mut a, &s, &series);
    assert_eq!(started.len(), 1, "once, not on each sample");
    let (at, active) = &started[0];
    assert_eq!(*at, T0 + 60, "held for memoryAlertMinutes (1)");
    assert_eq!(active.id, AlertId::Memory);
    assert_eq!(active.since, T0 + 60);
    assert_eq!(active.over_since, T0);
    assert!(active.notified);
    let c = active.culprit.as_ref().unwrap();
    assert_eq!((c.pid, c.started_at, c.kind), (2, 102, Kind::Lsp));
    assert_eq!(a.active().len(), 1, "it holds after the start");
}

#[test]
fn a_dip_before_the_minutes_starts_the_count_again() {
    let s = memory_only();
    let mut a = Alerts::default();
    let mut series: Vec<_> = every(T0, T0 + 50, 10)
        .map(|t| tree(t, 8 * GB, 0.0))
        .collect();
    series.push(tree(T0 + 60, GB, 0.0));
    series.extend(every(T0 + 70, T0 + 120, 10).map(|t| tree(t, 8 * GB, 0.0)));
    assert!(run(&mut a, &s, &series).is_empty());
    assert!(a.active().is_empty());
    let more: Vec<_> = vec![tree(T0 + 130, 8 * GB, 0.0)];
    assert_eq!(
        run(&mut a, &s, &more).len(),
        1,
        "60 s after the second crossing"
    );
}

#[test]
fn it_clears_only_under_the_hysteresis_for_a_minute() {
    let s = memory_only();
    let mut a = Alerts::default();
    let series: Vec<_> = every(T0, T0 + 60, 10)
        .map(|t| tree(t, 8 * GB, 0.0))
        .collect();
    assert_eq!(run(&mut a, &s, &series).len(), 1);
    // 1 + 6.9 = 7.9 GB: under 8 GB but within 5% of it: still holds, however long.
    let band: Vec<_> = every(T0 + 70, T0 + 400, 10)
        .map(|t| tree(t, 6 * GB + 9 * GB / 10, 0.0))
        .collect();
    run(&mut a, &s, &band);
    assert_eq!(a.active().len(), 1, "within the hysteresis band");
    // 1 + 6 = 7 GB: well under. Clears after 60 s of it, not before.
    let under: Vec<_> = every(T0 + 410, T0 + 460, 10)
        .map(|t| tree(t, 6 * GB, 0.0))
        .collect();
    run(&mut a, &s, &under);
    assert_eq!(a.active().len(), 1, "50 s under");
    run(&mut a, &s, &[tree(T0 + 470, 6 * GB, 0.0)]);
    assert!(a.active().is_empty(), "60 s under");
    let events: Vec<_> = a
        .events(T0 + 470)
        .map(|e| (e.id, e.started, e.at))
        .collect();
    assert_eq!(
        events,
        [
            (AlertId::Memory, true, T0 + 60),
            (AlertId::Memory, false, T0 + 470)
        ]
    );
}

#[test]
fn a_start_within_five_minutes_of_clearing_is_not_told_again() {
    let s = memory_only();
    let mut a = Alerts::default();
    let up = |from: u64| -> Vec<Snapshot> {
        every(from, from + 60, 10)
            .map(|t| tree(t, 8 * GB, 0.0))
            .collect()
    };
    let down = |from: u64| -> Vec<Snapshot> {
        every(from, from + 60, 10)
            .map(|t| tree(t, GB, 0.0))
            .collect()
    };
    assert!(run(&mut a, &s, &up(T0))[0].1.notified);
    run(&mut a, &s, &down(T0 + 70)); // cleared at T0 + 130
    let again = run(&mut a, &s, &up(T0 + 140));
    assert_eq!(again.len(), 1, "it holds again, amber");
    assert!(!again[0].1.notified, "cleared only 70 s before");
    run(&mut a, &s, &down(T0 + 210)); // cleared at T0 + 270
    let later = run(&mut a, &s, &up(T0 + 270 + REARM));
    assert!(later[0].1.notified, "clear for 5 min: told again");
}

#[test]
fn cpu_is_sustained_and_blames_the_one_that_used_the_most() {
    let s = AlertSettings {
        memory: false,
        ..AlertSettings::default()
    };
    let mut a = Alerts::default();
    // pid 2 at 70% steadily, pid 3 at 90% for one sample then 15%; total over 80% throughout.
    let series: Vec<_> = every(T0, T0 + 120, 10)
        .map(|t| {
            let spike = if t == T0 + 110 { 90.0 } else { 15.0 };
            snap(
                t,
                vec![
                    proc(1, Kind::Server, GB, 1.0),
                    proc(2, Kind::Agent, GB, 70.0),
                    proc(3, Kind::Terminal, GB, spike),
                ],
            )
        })
        .collect();
    let started = run(&mut a, &s, &series);
    assert_eq!(started.len(), 1);
    assert_eq!(started[0].0, T0 + 120, "held for cpuAlertMinutes (2)");
    let c = started[0].1.culprit.as_ref().unwrap();
    assert_eq!(
        c.pid, 2,
        "summed since the crossing, not the last sample's spike"
    );
    assert!((started[0].1.value - 86.0).abs() < 1e-6);
}

#[test]
fn the_cpu_culprit_is_weighted_by_the_seconds_each_sample_stands_for() {
    let s = AlertSettings {
        memory: false,
        ..AlertSettings::default()
    };
    let mut a = Alerts::default();
    let at = |t: u64, two: f32, three: f32| {
        snap(
            t,
            vec![
                proc(1, Kind::Server, GB, 1.0),
                proc(2, Kind::Agent, GB, two),
                proc(3, Kind::Terminal, GB, three),
            ],
        )
    };
    // The tab closed: every 10 s for a minute, pid 3 at 90% (5,490 %·s; 7 samples).
    let mut series: Vec<_> = every(T0, T0 + 60, 10).map(|t| at(t, 0.0, 90.0)).collect();
    // The tab open: every second for a minute, pid 2 at 85% (5,100 %·s; 60 samples).
    series.extend(every(T0 + 61, T0 + 120, 1).map(|t| at(t, 85.0, 0.0)));
    let started = run(&mut a, &s, &series);
    assert_eq!(started.len(), 1);
    let c = started[0].1.culprit.as_ref().unwrap();
    assert_eq!(c.pid, 3, "the most CPU-seconds, not the most samples");
}

#[test]
fn one_process_alert_is_off_by_default_and_names_the_process() {
    let mut a = Alerts::default();
    let big = vec![tree(T0, 5 * GB, 0.0)];
    let off = AlertSettings {
        memory: false,
        cpu: false,
        ..AlertSettings::default()
    };
    assert!(run(&mut a, &off, &big).is_empty());
    let on = AlertSettings {
        process: true,
        ..off
    };
    let started = run(&mut a, &on, &big);
    assert_eq!(started.len(), 1, "at once: no minutes for this one");
    assert_eq!(started[0].1.id, AlertId::Process);
    assert_eq!(started[0].1.culprit.as_ref().unwrap().pid, 2);
    assert_eq!(started[0].1.value, (5 * GB) as f64);
}

#[test]
fn uncounted_kinds_are_left_out() {
    let s = memory_only();
    let mut a = Alerts::default();
    let series: Vec<_> = every(T0, T0 + 60, 10)
        .map(|t| tree(t, 8 * GB, 0.0))
        .collect();
    let started: Vec<_> = series
        .iter()
        .flat_map(|snap| a.on_sample(snap, MEMORY, |k| k != Kind::Lsp, &s))
        .collect();
    assert!(started.is_empty(), "only the server's 1 GB counts");
}

#[test]
fn disk_rings_under_its_free_space_and_clears_above_the_margin() {
    let s = AlertSettings::default();
    let mut a = Alerts::default();
    assert!(a.on_disk(Some(30 * GB), T0, &s).is_empty());
    let started = a.on_disk(Some(18 * GB), T0 + 600, &s);
    assert_eq!(started.len(), 1);
    assert_eq!(started[0].id, AlertId::Disk);
    assert!(started[0].culprit.is_none());
    assert!(
        a.on_disk(None, T0 + 1200, &s).is_empty(),
        "unknown: unchanged"
    );
    assert_eq!(a.active().len(), 1);
    a.on_disk(Some(20 * GB + GB / 2), T0 + 1800, &s);
    assert_eq!(a.active().len(), 1, "above 20 GB but within 5%");
    a.on_disk(Some(22 * GB), T0 + 2400, &s);
    assert!(a.active().is_empty());
}

#[test]
fn switching_an_alert_off_clears_it_at_once() {
    let mut a = Alerts::default();
    let s = memory_only();
    let series: Vec<_> = every(T0, T0 + 60, 10)
        .map(|t| tree(t, 8 * GB, 0.0))
        .collect();
    run(&mut a, &s, &series);
    assert_eq!(a.active().len(), 1);
    let off = AlertSettings { memory: false, ..s };
    a.apply(&off, T0 + 70);
    assert!(a.active().is_empty());
    assert_eq!(a.events(T0 + 70).last().map(|e| e.started), Some(false));
}

#[test]
fn events_older_than_a_day_drop_out_without_a_new_one() {
    let mut a = Alerts::default();
    let s = memory_only();
    let series: Vec<_> = every(T0, T0 + 60, 10)
        .map(|t| tree(t, 8 * GB, 0.0))
        .collect();
    run(&mut a, &s, &series);
    let started = T0 + 60;
    assert_eq!(a.events(started + 24 * 3600).count(), 1, "a day old");
    assert_eq!(
        a.events(started + 24 * 3600 + 1).count(),
        0,
        "over a day old, though no event came since"
    );
}

#[test]
fn the_memory_culprit_follows_the_biggest_while_it_holds() {
    let s = memory_only();
    let mut a = Alerts::default();
    let series: Vec<_> = every(T0, T0 + 60, 10)
        .map(|t| tree(t, 8 * GB, 0.0))
        .collect();
    run(&mut a, &s, &series);
    let bigger = snap(
        T0 + 70,
        vec![
            proc(1, Kind::Server, GB, 1.0),
            proc(2, Kind::Lsp, 3 * GB, 0.0),
            proc(4, Kind::Agent, 6 * GB, 0.0),
        ],
    );
    run(&mut a, &s, &[bigger]);
    assert_eq!(a.active()[0].culprit.as_ref().unwrap().pid, 4);
}
