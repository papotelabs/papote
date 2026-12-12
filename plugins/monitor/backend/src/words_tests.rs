use super::*;
use crate::config::GB;

const T0: u64 = 1_800_000_000;

fn culprit(kind: Kind, rss: u64) -> Culprit {
    Culprit {
        pid: 17702,
        started_at: 5,
        name: "rust-analyzer".into(),
        kind,
        rss,
        cpu: 12.4,
    }
}

fn active(id: AlertId, value: f64, bar: f64, c: Option<Culprit>) -> Active {
    Active {
        id,
        since: T0,
        over_since: T0 - 60,
        value,
        bar,
        culprit: c,
        notified: true,
    }
}

fn point(t: u64, rss: u64) -> Point {
    Point {
        t,
        cpu: 0.0,
        rss,
        cpu_max: 0.0,
        rss_max: rss,
    }
}

#[test]
fn sizes_read_as_the_tab_writes_them() {
    assert_eq!(bytes(0), "0 B");
    assert_eq!(bytes(820 * 1024 * 1024), "820 MB");
    assert_eq!(bytes(84 * GB / 10), "8.4 GB");
    assert_eq!(bytes(20 * GB), "20 GB");
}

#[test]
fn the_memory_notice_names_the_culprit_its_climb_and_the_owner_remedy() {
    let a = active(
        AlertId::Memory,
        (84 * GB / 10) as f64,
        (8 * GB) as f64,
        Some(culprit(Kind::Lsp, 58 * GB / 10)),
    );
    let f = NoticeFacts {
        memory: 32 * GB,
        climb: Some((12 * GB / 10, 20)),
        ..NoticeFacts::default()
    };
    let (title, body) = notice(&a, 1, &f);
    assert_eq!(title, "Papote is using 8.4 GB, 26% of memory");
    assert_eq!(
        body,
        "rust-analyzer (PID 17702, language server) grew from 1.2 GB to 5.8 GB in the last 20 minutes. To free it, restart it from its plugin."
    );
    let (_, body) = notice(&a, 1, &NoticeFacts { climb: None, ..f });
    assert!(body.starts_with("rust-analyzer (PID 17702, language server) holds 5.8 GB."));
    assert!(
        !body.contains("stop it"),
        "Monitor never offers to stop it itself"
    );
}

#[test]
fn the_other_notices() {
    let cpu = active(AlertId::Cpu, 86.0, 80.0, Some(culprit(Kind::Agent, GB)));
    let (title, body) = notice(&cpu, 2, &NoticeFacts::default());
    assert_eq!(title, "CPU above 80% for 2 min");
    assert!(body.contains("86%") && body.contains("at 12% now") && body.contains("conversation"));
    let disk = active(AlertId::Disk, (18 * GB) as f64, (20 * GB) as f64, None);
    let f = NoticeFacts {
        mount: Some("C:\\".into()),
        data_folder: Some(42 * GB / 10),
        ..NoticeFacts::default()
    };
    let (title, body) = notice(&disk, 0, &f);
    assert_eq!(title, "Only 18 GB free on C:\\");
    assert!(body.starts_with("Papote's data folder takes 4.2 GB. The alert is under 20 GB."));
    let one = active(
        AlertId::Process,
        (5 * GB) as f64,
        (4 * GB) as f64,
        Some(culprit(Kind::Lsp, 5 * GB)),
    );
    assert_eq!(
        notice(&one, 0, &NoticeFacts::default()).0,
        "rust-analyzer is using 5.0 GB"
    );
}

#[test]
fn a_climb_is_told_only_when_it_grew_and_is_old_enough() {
    let now = T0;
    let pts = [
        point(now - 1500, GB),
        point(now - 1200, GB),
        point(now - 60, 5 * GB),
    ];
    assert_eq!(
        climb(&pts, now, 5 * GB),
        Some((GB, 20)),
        "from the first point of the 20 min"
    );
    assert_eq!(climb(&pts, now, GB), None, "no growth");
    assert_eq!(
        climb(&[point(now - 30, GB)], now, 5 * GB),
        None,
        "under a minute"
    );
    assert_eq!(climb(&[], now, GB), None);
}

#[test]
fn the_status_item_shows_memory_and_cpu_then_turns_amber_on_the_culprit() {
    let usage = Usage {
        rss: 38 * GB / 10,
        cpu: 22.3,
        sampled: true,
    };
    let v = status(ITEM_USAGE, usage, &[], Some("dev"));
    assert_eq!(
        v,
        json!({ "text": "3.8 GB · CPU 22%", "icon": "activity", "tone": "neutral",
                "tooltip": "Papote's memory and CPU", "link": "/w/dev/monitor" })
    );
    assert_eq!(
        status(ITEM_MEMORY, usage, &[], Some("dev"))["text"],
        "3.8 GB"
    );
    assert_eq!(
        status(ITEM_ALERT, usage, &[], Some("dev")),
        json!({ "text": "", "tone": "neutral", "tooltip": "No alert" }),
        "nothing drawn and no link while no alert holds"
    );

    let mem = active(AlertId::Memory, 9e9, 8e9, Some(culprit(Kind::Lsp, 5 * GB)));
    let disk = active(AlertId::Disk, 1e9, 2e9, None);
    let v = status(ITEM_ALERT, usage, &[&mem, &disk], Some("dev"));
    assert_eq!(
        v,
        json!({ "text": "3.8 GB · CPU 22%", "icon": "triangle-alert", "tone": "warning",
                "tooltip": "Memory over the alert (and 1 more). Opens Processes filtered to rust-analyzer",
                "link": "/w/dev/monitor/processes/17702?filter=pid:17702" })
    );
    let v = status(ITEM_USAGE, usage, &[&disk], Some("dev"));
    assert_eq!(v["link"], "/w/dev/monitor", "no culprit: the tab");
    assert!(status(ITEM_USAGE, usage, &[], None).get("link").is_none());
    let none = Usage {
        sampled: false,
        ..usage
    };
    assert_eq!(status(ITEM_USAGE, none, &[], None)["text"], "…");
}
