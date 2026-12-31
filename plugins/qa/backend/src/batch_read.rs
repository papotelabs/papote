//! The tool `read_batch { batch, from? }`: the runs of a batch, in the order given to
//! `createBatch`, a page at a time. A large batch's task names the batch instead of listing it
//! ([`crate::prompt_batch`]): this is how the agent gets every run and scenario. A batch is the
//! tab's, so its scenarios are the main checkout's, what the tab shows, whatever worktree the
//! agent works in ([`crate::worktree`]). A page's answer is held within [`PAGE`] characters.

use crate::model::str_of;
use crate::paging::{PAGE, json_len};
use crate::plugin::Qa;
use crate::prompt::{LABEL, label};
use crate::scenario::{MAX_NAME, MAX_SCRIPT, MAX_TAG, MAX_TAGS};
use papote_plugin_sdk::Args;
use serde_json::{Value, json};

/// Whether `id` is a batch id: `b`, the creation time in digits, a short suffix of `0-9a-z`.
fn check_batch_id(id: &str) -> Result<(), String> {
    let rest = id.strip_prefix('b').unwrap_or_default();
    let fine = id.len() <= 40
        && rest.starts_with(|c: char| c.is_ascii_digit())
        && rest
            .chars()
            .all(|c| c.is_ascii_digit() || c.is_ascii_lowercase());
    if fine {
        Ok(())
    } else {
        Err(format!(
            "{:?} is not a batch id (your task gives it, like b1766300000000ab12).",
            label(id, LABEL)
        ))
    }
}

/// The tags as an entry shows them: at most [`MAX_TAGS`], each at most [`MAX_TAG`] characters,
/// a longer one or a longer list ending in `…`.
fn tags_of(tags: &[String]) -> Vec<String> {
    let mut shown: Vec<String> = tags
        .iter()
        .take(MAX_TAGS)
        .map(|t| label(t, MAX_TAG))
        .collect();
    if tags.len() > MAX_TAGS {
        shown.push("…".into());
    }
    shown
}

impl Qa {
    /// The entry of run `run` at `position`: its scenario as it is now in the main checkout, by
    /// the id the run holds (a move or a rename rewrites it), or the name the run kept when the
    /// scenario is gone.
    fn batch_entry(&self, position: u64, run: &Value) -> Value {
        let id = str_of(run, "scenario");
        let mut entry = json!({
            "position": position,
            "runId": str_of(run, "id"),
            "scenario": id,
            "state": str_of(run, "state"),
        });
        match self.store.scenario(id) {
            Ok(Some(s)) => {
                entry["name"] = json!(label(&s.name, MAX_NAME));
                entry["script"] = json!(label(&s.script, MAX_SCRIPT));
                entry["tags"] = json!(tags_of(&s.tags));
            }
            found => {
                entry["name"] = json!(label(str_of(run, "scenarioName"), MAX_NAME));
                entry["script"] = json!("");
                entry["tags"] = json!([]);
                let why = match found {
                    Err(e) => format!("its file cannot be read: {}", label(&e, LABEL)),
                    _ => "it was deleted".to_owned(),
                };
                entry["note"] = json!(format!(
                    "This scenario no longer exists ({why}): begin its run and end it failed with this reason."
                ));
            }
        }
        entry
    }

    /// `read_batch { batch, from? }`: `{ batch, total, from, scenarios, next }`, the entries from
    /// position `from` (1 when left out) that fit [`PAGE`], at least one; `next` is the `from` of
    /// the next page, or null after the last.
    pub(crate) fn read_batch(&self, args: &Value) -> Result<Value, String> {
        let a = Args::new(args);
        a.only(&["batch", "from"])?;
        let batch = a.string("batch")?;
        check_batch_id(batch)?;
        let mut runs: Vec<Value> = self
            .runs_now()?
            .into_iter()
            .filter(|r| str_of(r, "batch") == batch)
            .collect();
        if runs.is_empty() {
            return Err(format!(
                "No run belongs to the batch {batch}: check the id your task gives (its runs may have been dropped or pruned)."
            ));
        }
        // By position (a run written before positions were kept goes by its start, then id).
        runs.sort_by_key(|r| {
            let start = r["startedAt"].as_u64();
            (
                r["position"].as_u64().unwrap_or(u64::MAX),
                start,
                str_of(r, "id").to_owned(),
            )
        });
        let positioned: Vec<(u64, &Value)> = runs
            .iter()
            .enumerate()
            .map(|(i, r)| (r["position"].as_u64().unwrap_or(i as u64 + 1), r))
            .collect();
        let last = positioned.last().map_or(0, |(p, _)| *p);
        let from = a.opt_int("from", 1..=u64::from(u32::MAX))?.unwrap_or(1);
        if from > last {
            return Err(format!(
                "from {from} is past the end of the batch: its last position is {last}."
            ));
        }
        let mut page = json!({
            "batch": batch, "total": runs.len(), "from": from, "scenarios": [], "next": last,
        });
        let mut used = json_len(&page);
        let mut entries = Vec::new();
        let mut next = Value::Null;
        for (position, run) in positioned.into_iter().filter(|(p, _)| *p >= from) {
            let entry = self.batch_entry(position, run);
            let size = json_len(&entry) + 1;
            if !entries.is_empty() && used + size > PAGE {
                next = json!(position);
                break;
            }
            used += size;
            entries.push(entry);
        }
        page["scenarios"] = json!(entries);
        page["next"] = next;
        Ok(page)
    }
}
