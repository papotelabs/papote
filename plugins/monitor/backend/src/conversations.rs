//! Memory by conversation: for each conversation that owns processes now (its `claude`, a
//! compaction's `claude`, and what they start), how many processes, their memory now and the peak
//! of their sum over the range. The `byConversation` part of the `processes` answer, which the
//! Memory page's **By conversation** card reads. Pure.

use crate::history::{History, Snapshot};
use crate::series::Range;
use serde_json::{Value, json};
use std::collections::HashMap;

/// One conversation's processes now.
#[derive(Default)]
struct Sum<'a> {
    title: Option<&'a str>,
    workspace: Option<&'a str>,
    processes: usize,
    rss: u64,
}

/// The conversations owning processes in `snap`, most memory first (then by id), each
/// `{ id, title, workspace, processes, memoryNow, memoryPeak }`: `memoryPeak` is the largest sum of
/// its processes sampled over `range`, never under `memoryNow`. A compaction's processes count
/// with their conversation; the title and workspace are those the core gave, `null` when unknown.
pub fn by_conversation(snap: &Snapshot, history: &History, range: Range) -> Value {
    let mut sums: HashMap<&str, Sum<'_>> = HashMap::new();
    for p in &snap.procs {
        let Some(owner) = &p.owner else { continue };
        let Some(id) = owner.conversation() else {
            continue;
        };
        let sum = sums.entry(id).or_default();
        sum.processes += 1;
        sum.rss = sum.rss.saturating_add(p.rss);
        // The conversation's own row names it best; a compaction's says the same of it.
        let own = &owner.owner;
        if sum.title.is_none() || own["kind"] == "conversation" {
            sum.title = own["title"].as_str().or(sum.title);
            sum.workspace = own["workspace"].as_str().or(sum.workspace);
        }
    }
    let mut rows: Vec<(&str, Sum<'_>)> = sums.into_iter().collect();
    rows.sort_by(|(a, x), (b, y)| y.rss.cmp(&x.rss).then(a.cmp(b)));
    rows.into_iter()
        .map(|(id, s)| {
            let peak = history
                .conversation(id)
                .map_or(0, |series| series.peaks(range, snap.at).0);
            json!({
                "id": id,
                "title": s.title,
                "workspace": s.workspace,
                "processes": s.processes,
                "memoryNow": s.rss,
                "memoryPeak": peak.max(s.rss),
            })
        })
        .collect()
}

#[cfg(test)]
#[path = "conversations_tests.rs"]
mod tests;
