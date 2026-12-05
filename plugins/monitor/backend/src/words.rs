//! What the person reads outside the tab: the notice an alert raises and the status item's
//! value (wiki: Monitor plugin › The status item and the alert; mockup `alert`).
//!
//! **English only.** A notice and a status value carry no locale (the backend is never told
//! one), as the demo's status item; sizes are binary (1 GB = 1024³ bytes), as the tab counts.

use crate::alerts::{Active, AlertId, Culprit};
use crate::kind::Kind;
use crate::series::Point;
use serde_json::{Value, json};

/// How far back a culprit's climb is told.
pub const CLIMB_SPAN: u64 = 20 * 60;

/// The status items the manifest declares, one per `statusItem` choice that shows one.
pub const ITEM_USAGE: &str = "usage";
pub const ITEM_MEMORY: &str = "memory";
pub const ITEM_ALERT: &str = "alert";
pub const ITEMS: [&str; 3] = [ITEM_USAGE, ITEM_MEMORY, ITEM_ALERT];

/// `8.4 GB`, `820 MB`, `12 KB`: one decimal under 10, none above.
pub fn bytes(n: u64) -> String {
    const UNITS: [&str; 5] = ["B", "KB", "MB", "GB", "TB"];
    let mut value = n as f64;
    let mut unit = 0;
    while value >= 1024.0 && unit < UNITS.len() - 1 {
        value /= 1024.0;
        unit += 1;
    }
    if unit == 0 || value >= 10.0 {
        format!("{value:.0} {}", UNITS[unit])
    } else {
        format!("{value:.1} {}", UNITS[unit])
    }
}

/// A culprit as the notice names it: `rust-analyzer (PID 17702, language server)`.
fn who(c: &Culprit) -> String {
    let kind = match c.kind {
        Kind::Server => "papote-server itself",
        Kind::Agent => "agent session",
        Kind::Lsp => "language server",
        Kind::Plugin => "plugin process",
        Kind::Terminal => "terminal",
        Kind::Other => "started by Papote",
    };
    format!("{} (PID {}, {kind})", c.name, c.pid)
}

/// The owner's remedy: Monitor only reads, so it never offers to stop anything itself.
fn remedy(kind: Kind) -> &'static str {
    match kind {
        Kind::Server => "Restarting Papote frees it.",
        Kind::Agent => "Ending its conversation frees it.",
        Kind::Lsp => "To free it, restart it from its plugin.",
        Kind::Plugin => "To free it, reload its plugin.",
        Kind::Terminal => "To free it, stop what runs in that terminal.",
        Kind::Other => "Its owner can stop it.",
    }
}

/// A process's climb over the last [`CLIMB_SPAN`]: its memory then and the minutes since, from
/// its points; `None` when it did not grow by a tenth or has no point that old.
pub fn climb(points: &[Point], now: u64, rss: u64) -> Option<(u64, u64)> {
    let from = now.saturating_sub(CLIMB_SPAN);
    let first = points.iter().find(|p| p.t >= from)?;
    let minutes = now.saturating_sub(first.t) / 60;
    (minutes >= 1 && first.rss.saturating_mul(11) < rss.saturating_mul(10))
        .then_some((first.rss, minutes))
}

/// The facts a notice needs beyond the alert.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct NoticeFacts {
    /// The computer's memory, bytes.
    pub memory: u64,
    /// The culprit's climb ([`climb`]).
    pub climb: Option<(u64, u64)>,
    /// The disk alert's drive and the data folder's size.
    pub mount: Option<String>,
    pub data_folder: Option<u64>,
}

/// The notice an alert's start raises: its title and body.
pub fn notice(a: &Active, minutes: u64, f: &NoticeFacts) -> (String, String) {
    let culprit_line = |c: &Culprit| match f.climb {
        Some((from, m)) => format!(
            "{} grew from {} to {} in the last {m} minutes. {}",
            who(c),
            bytes(from),
            bytes(c.rss),
            remedy(c.kind)
        ),
        None => format!("{} holds {}. {}", who(c), bytes(c.rss), remedy(c.kind)),
    };
    match a.id {
        AlertId::Memory => {
            let share = percent(a.value, f.memory as f64);
            let title = format!(
                "Papote is using {}, {share}% of memory",
                bytes(a.value as u64)
            );
            let body = a.culprit.as_ref().map(culprit_line).unwrap_or_default();
            (title, body)
        }
        AlertId::Cpu => {
            let title = format!("CPU above {:.0}% for {minutes} min", a.bar);
            let body = match &a.culprit {
                Some(c) => format!(
                    "Papote's processes use {:.0}% of the computer. The busiest is {}, at {:.0}% now. {}",
                    a.value,
                    who(c),
                    c.cpu,
                    remedy(c.kind)
                ),
                None => format!("Papote's processes use {:.0}% of the computer.", a.value),
            };
            (title, body)
        }
        AlertId::Process => {
            let title = match &a.culprit {
                Some(c) => format!("{} is using {}", c.name, bytes(c.rss)),
                None => format!("A process is above {}", bytes(a.bar as u64)),
            };
            let body = a.culprit.as_ref().map(culprit_line).unwrap_or_default();
            (title, body)
        }
        AlertId::Disk => {
            let on = f
                .mount
                .as_deref()
                .map(|m| format!(" on {m}"))
                .unwrap_or_default();
            let title = format!("Only {} free{on}", bytes(a.value as u64));
            let data = f
                .data_folder
                .map(|d| format!("Papote's data folder takes {}. ", bytes(d)))
                .unwrap_or_default();
            let body = format!(
                "{data}The alert is under {}. Monitor's Disk page shows what fills it.",
                bytes(a.bar as u64)
            );
            (title, body)
        }
    }
}

fn percent(part: f64, whole: f64) -> u64 {
    if whole <= 0.0 {
        0
    } else {
        (part * 100.0 / whole).round() as u64
    }
}

/// Where an item or a bell entry opens: Processes filtered to the culprit, else Overview.
pub fn link(workspace: Option<&str>, culprit: Option<&Culprit>) -> Option<String> {
    let ws = workspace.filter(|w| !w.is_empty())?;
    Some(match culprit {
        Some(c) => format!("/w/{ws}/monitor/processes/{0}?filter=pid:{0}", c.pid),
        None => format!("/w/{ws}/monitor"),
    })
}

/// What the status item shows now.
#[derive(Debug, Clone, Copy)]
pub struct Usage {
    pub rss: u64,
    pub cpu: f32,
    /// Whether a sample was taken yet.
    pub sampled: bool,
}

/// The value of status item `item` ([`ITEMS`]): memory and CPU (`usage`), memory only, or only
/// during an alert (`alert`). Amber with a warning icon while an alert holds, opening on its
/// culprit; the first alert (memory, process, cpu, disk) is the one named.
pub fn status(item: &str, usage: Usage, active: &[&Active], workspace: Option<&str>) -> Value {
    let alert = active.first();
    if item == ITEM_ALERT && alert.is_none() {
        // A value cannot hide its item: the closest is one with nothing drawn and no link.
        return json!({ "text": "", "tone": "neutral", "tooltip": "No alert" });
    }
    let text = if !usage.sampled {
        String::from("…")
    } else if item == ITEM_MEMORY {
        bytes(usage.rss)
    } else {
        format!("{} · CPU {:.0}%", bytes(usage.rss), usage.cpu)
    };
    let mut value = match alert {
        Some(a) => {
            let what = match a.id {
                AlertId::Memory => "Memory over the alert",
                AlertId::Cpu => "CPU over the alert",
                AlertId::Process => "A process over the alert",
                AlertId::Disk => "Little disk space left",
            };
            let more = if active.len() > 1 {
                format!(" (and {} more)", active.len() - 1)
            } else {
                String::new()
            };
            let opens = match &a.culprit {
                Some(c) => format!(". Opens Processes filtered to {}", c.name),
                None => String::new(),
            };
            json!({
                "text": text,
                "icon": "triangle-alert",
                "tone": "warning",
                "tooltip": format!("{what}{more}{opens}"),
            })
        }
        None => json!({
            "text": text,
            "icon": "activity",
            "tone": "neutral",
            "tooltip": if item == ITEM_MEMORY { "Papote's memory" } else { "Papote's memory and CPU" },
        }),
    };
    if let Some(link) = link(workspace, alert.and_then(|a| a.culprit.as_ref())) {
        value["link"] = json!(link);
    }
    value
}

/// The alert's minutes setting, for the cpu notice's title.
pub fn minutes(id: AlertId, s: &crate::config::AlertSettings) -> u64 {
    match id {
        AlertId::Memory => s.memory_minutes,
        AlertId::Cpu => s.cpu_minutes,
        AlertId::Process | AlertId::Disk => 0,
    }
}

#[cfg(test)]
#[path = "words_tests.rs"]
mod tests;
