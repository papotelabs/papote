//! `read_run` (wiki: Runner plugin, Agent tools; Decision 6): any run's state and log, whoever
//! started it. The log is the stored one ([`crate::stored`]), brought up to date from the core's
//! ring first, so a live run reads to what it printed a moment ago and an ended one the core
//! forgot still reads. The text is plain lines, fenced as untrusted ([`crate::logtext`]).

use super::Runner;
use super::agent::brief;
use crate::history::{as_run, log_kept};
use crate::logtext::{Pattern, fence, last_within, lines_of, text_of_records};
use crate::pump::is_final;
use crate::stored::{SHOWN_BYTES, is_run_id};
use crate::tools::{MAX_CHARS_DEFAULT, MAX_CHARS_MAX, MAX_CHARS_MIN, POLL, READ_LINES_DEFAULT, READ_LINES_MAX, WAIT_DEFAULT_S, WAIT_MAX_S};
use papote_plugin_sdk::{Args, Outbox, ToolResult};
use serde_json::{Value, json};

impl Runner {
    pub(super) fn read_run(&mut self, args: &Args<'_>, out: &mut Outbox) -> Result<ToolResult, String> {
        let id = args.string("run")?;
        if !is_run_id(id) {
            return Err(format!("{id} is not a run id: list_runs gives them (x_7)"));
        }
        let cursor = args.opt_int_at_least("cursor", 0)?;
        let lines = args.opt_int("lines", 1..=READ_LINES_MAX)?.unwrap_or(READ_LINES_DEFAULT) as usize;
        let grep = args.opt_string("grep")?.map(Pattern::parse).transpose()?;
        let max_chars = args.opt_int("maxChars", MAX_CHARS_MIN..=MAX_CHARS_MAX)?.unwrap_or(MAX_CHARS_DEFAULT) as usize;
        let timeout = args.opt_int("timeoutS", 1..=WAIT_MAX_S)?;
        let until = args.opt_string("until")?.map(Pattern::parse).transpose()?;
        let waits = timeout.is_some() || until.is_some();
        let deadline = self.clock.now() + std::time::Duration::from_secs(timeout.unwrap_or(WAIT_DEFAULT_S));
        // One read, or one per poll while waiting. The cursor is the same in each: where the log
        // is read from, so a line is looked at again until the wait ends.
        let (run, next, skipped, picked, reason) = loop {
            if let Err(why) = self.pump.follow(self.core.as_mut(), id, out) {
                eprintln!("runner: the log of {id} was not brought up to date before an agent read it: {why}");
            }
            let run = self.run_record(id).ok_or_else(|| format!("there is no run {id}: list_runs gives the runs of this workspace"))?;
            let (records, next, skipped) = self.stored_from(id, cursor)?;
            let all = lines_of(&text_of_records(&records));
            let picked: Vec<String> = match &grep {
                Some(p) => all.iter().filter(|l| p.matches(l)).cloned().collect(),
                None => all,
            };
            if !waits {
                break (run, next, skipped, picked, None);
            }
            let reason = if until.as_ref().is_some_and(|p| picked.iter().any(|l| p.matches(l))) {
                "matched"
            } else if is_final(&run) {
                "ended"
            } else if self.clock.now() >= deadline {
                "timeout"
            } else {
                self.clock.sleep(POLL);
                continue;
            };
            break (run, next, skipped, picked, Some(reason));
        };
        let from = picked.len().saturating_sub(lines);
        let (shown, cut) = last_within(&picked[from..], max_chars);
        let mut answer = brief(&run);
        answer["run"] = answer["id"].take();
        if let Some(o) = answer.as_object_mut() {
            o.remove("id");
        }
        answer["cursor"] = json!(next);
        answer["lines"] = json!(shown.len());
        if grep.is_some() {
            answer["matched"] = json!(picked.len());
        }
        if from > 0 || cut || skipped > 0 {
            answer["truncated"] = json!(true);
        }
        if let Some(d) = run["dropped"].as_u64().filter(|d| *d > 0) {
            answer["dropped"] = json!(d);
        }
        if let Some(reason) = reason {
            answer["waited"] = json!({ "until": reason });
        }
        answer["log"] = json!(if log_kept(&run) { "kept" } else { "removed" });
        answer["text"] = json!(fence(&shown.join("\n")));
        Ok(ToolResult::json(&answer))
    }

    /// The run as the core holds it, else as the history keeps it.
    fn run_record(&mut self, id: &str) -> Option<Value> {
        let held = self.runs().unwrap_or_default().into_iter().find(|r| r["id"] == id);
        let kept = self.pump.history.read().into_iter().find(|r| r["id"] == id);
        match (held, kept) {
            (Some(mut r), Some(k)) => {
                r["log"] = k["log"].clone();
                Some(r)
            }
            (Some(r), None) => Some(r),
            (None, Some(k)) => Some(as_run(&k)),
            (None, None) => None,
        }
    }

    /// The stored records of `id` from `cursor` (a place a read gave back), or from the start of
    /// its last [`SHOWN_BYTES`], at most that much: the records, where the next read starts, and
    /// how much was left out before them.
    fn stored_from(&self, id: &str, cursor: Option<u64>) -> Result<(Vec<Value>, u64, u64), String> {
        let bad = |why: String| format!("{why}: give back a cursor read_run answered, or none");
        let Some(first) = self.pump.logs.page(id, cursor).map_err(bad)? else {
            return Ok((Vec::new(), cursor.unwrap_or(0), 0));
        };
        let (start, skipped) = (first.from, first.skipped);
        let (mut records, mut next, size) = (first.records, first.next, first.size);
        while next < size && next - start < SHOWN_BYTES {
            let Some(page) = self.pump.logs.page(id, Some(next)).map_err(bad)? else { break };
            if page.next == next {
                break;
            }
            records.extend(page.records);
            next = page.next;
        }
        Ok((records, next, skipped))
    }
}
