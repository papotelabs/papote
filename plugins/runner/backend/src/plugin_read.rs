//! `read_run` (wiki: Runner plugin, Agent tools; Decision 6): any run's state and log, whoever
//! started it. The log is the stored one ([`crate::stored`]), brought up to date from the core's
//! ring by the pump first ([`crate::pump::Pump::follow`], the ring's only reader), so a live run
//! reads to what it printed a moment ago and an ended one the core forgot still reads. The text
//! is plain lines, fenced as untrusted ([`crate::logtext`]). `start`'s and `restart`'s wait read
//! the same way ([`Runner::follow_log`]).

use super::Runner;
use super::agent::brief;
use crate::history::{as_run, log_kept};
use crate::logtext::{Pattern, fence, last_within, lines_of, push_records};
use crate::pump::is_final;
use crate::stored::{SHOWN_BYTES, is_run_id};
use crate::tools::{MAX_CHARS_DEFAULT, MAX_CHARS_MAX, MAX_CHARS_MIN, POLL, READ_LINES_DEFAULT, READ_LINES_MAX, WAIT_DEFAULT_S, WAIT_MAX_S};
use papote_plugin_sdk::{Args, Outbox, ToolResult};
use serde_json::{Value, json};
use std::time::Duration;

/// A line that ends a wait.
pub(super) type Stop<'a> = &'a dyn Fn(&str) -> bool;

/// What a read of a run's stored log found ([`Runner::follow_log`]).
pub(super) struct Followed {
    /// The run, as the core holds it or the history keeps it.
    pub run: Value,
    /// Where the next read starts.
    pub next: u64,
    /// Bytes left out before the first record read.
    pub skipped: u64,
    /// The plain lines read.
    pub lines: Vec<String>,
    /// Why a wait stopped: `matched`, `ended` or `timeout`; none without a wait.
    pub reason: Option<&'static str>,
    /// The first line that ended the wait.
    pub matched: Option<String>,
}

/// What a read says about the run's log: lines it dropped, why a wait stopped, whether it is kept.
fn add_run_notes(answer: &mut Value, run: &Value, reason: Option<&str>) {
    if let Some(d) = run["dropped"].as_u64().filter(|d| *d > 0) {
        answer["dropped"] = json!(d);
    }
    if let Some(reason) = reason {
        answer["waited"] = json!({ "until": reason });
    }
    answer["log"] = json!(if log_kept(run) { "kept" } else { "removed" });
}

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
        let kept = |l: &str| grep.as_ref().is_none_or(|g| g.matches(l));
        let stops = |l: &str| kept(l) && until.as_ref().is_some_and(|u| u.matches(l));
        let wait = (timeout.is_some() || until.is_some()).then(|| (&stops as Stop<'_>, Duration::from_secs(timeout.unwrap_or(WAIT_DEFAULT_S))));
        // The cursor is the same throughout a wait: where the log is read from, so a line is
        // looked at again until the wait ends.
        let f = self.follow_log(id, cursor, wait, out)?;
        let picked: Vec<String> = f.lines.into_iter().filter(|l| kept(l)).collect();
        let from = picked.len().saturating_sub(lines);
        let (shown, cut) = last_within(&picked[from..], max_chars);
        let mut answer = brief(&f.run);
        answer["run"] = answer["id"].take();
        if let Some(o) = answer.as_object_mut() {
            o.remove("id");
        }
        answer["cursor"] = json!(f.next);
        answer["lines"] = json!(shown.len());
        if grep.is_some() {
            answer["matched"] = json!(picked.len());
        }
        if from > 0 || cut || f.skipped > 0 {
            answer["truncated"] = json!(true);
        }
        add_run_notes(&mut answer, &f.run, f.reason);
        answer["text"] = json!(fence(&shown.join("\n")));
        Ok(ToolResult::json(&answer))
    }

    /// Reads run `id`'s stored log from `cursor`, stored to its end first. With `wait` (a line
    /// that stops it, and how long at most), reads on every [`POLL`] until such a line comes,
    /// the run ends or the time is up. Each poll stores what the run printed since and reads
    /// only that from the file; the run's record is asked again only once it has ended.
    pub(super) fn follow_log(&mut self, id: &str, cursor: Option<u64>, wait: Option<(Stop<'_>, Duration)>, out: &mut Outbox) -> Result<Followed, String> {
        self.store_to_end(id, out);
        let mut run = self.run_record(id).ok_or_else(|| format!("there is no run {id}: list_runs gives the runs of this workspace"))?;
        let (records, mut next, skipped) = self.stored_from(id, cursor)?;
        let mut text = String::new();
        push_records(&mut text, &records);
        let Some((stops, within)) = wait else {
            return Ok(Followed { run, next, skipped, lines: lines_of(&text), reason: None, matched: None });
        };
        let deadline = self.clock.now() + within;
        loop {
            let lines = lines_of(&text);
            let matched = lines.iter().find(|l| stops(l)).cloned();
            let reason = if matched.is_some() {
                "matched"
            } else if is_final(&run) {
                "ended"
            } else if self.clock.now() >= deadline {
                "timeout"
            } else {
                self.clock.sleep(POLL);
                self.store_to_end(id, out);
                if !self.pump.is_tracked(id) {
                    // Stored to its end: the run has ended (or the core forgot it).
                    run = self.run_record(id).unwrap_or(run);
                }
                let (more, after, _) = self.stored_from(id, Some(next))?;
                push_records(&mut text, &more);
                next = after;
                continue;
            };
            return Ok(Followed { run, next, skipped, lines, reason: Some(reason), matched });
        }
    }

    /// Has the pump store what run `id` printed so far; a failure is logged, the file read as is.
    fn store_to_end(&mut self, id: &str, out: &mut Outbox) {
        if let Err(why) = self.pump.follow(self.core.as_mut(), id, out) {
            eprintln!("runner: the log of {id} was not brought up to date before an agent read it: {why}");
        }
    }

    /// The run as the core holds it, else as the history keeps it.
    fn run_record(&mut self, id: &str) -> Option<Value> {
        let held = match self.runs() {
            Ok(runs) => runs.into_iter().find(|r| r["id"] == id),
            Err(why) => {
                eprintln!("runner: the core's runs could not be read, so {id} is read from the history: {why}");
                None
            }
        };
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
