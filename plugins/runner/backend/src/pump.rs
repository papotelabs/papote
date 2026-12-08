//! The pump (wiki: Runner plugin, Logs and history): a timer, every 250 ms while a run is not
//! stored to its end, that is **the only reader of the core's ring**. Each tick reads what each
//! run printed since its cursor (`run.read`), appends it to the run's stored log
//! ([`crate::stored`]) and sends it to every view as [`FEED`], `{ run, at, next, records }`:
//! the records and the offsets in the file they span. A view keeps its own place in the file,
//! so it takes a record once whatever the number of windows, and reads what it missed with the
//! `log` handler. Bytes the ring dropped before they were read become a note.
//!
//! Once a run has ended and its log is stored to the end, the pump writes its end record, ends
//! its history record ([`crate::history`]), applies the rotation, asks the core to `run.forget`
//! it, and sends [`RUN_ENDED`]. Each run record a list or a read gives is kept until the core
//! forgets the run ([`Pump::live_runs`]): what a view that may not ask the core reads.
//!
//! A list that fails for another reason than the core's refusal keeps the timer, and is made
//! again at the next tick. The refusal is told from its words ([`NO_CALLER`]): the core gives no
//! code for it.
//!
//! The core answers a tick's `run.list`, `run.read` and `run.forget` (not `run.start` or
//! `run.stop`). The first tick of a component lists the core's runs: one the history holds with
//! no end and the core no longer has **ended when Papote restarted**; one the history lacks is
//! added; the cursor of each comes from its file ([`crate::stored::Logs::resume`]), so a Reload
//! or the idle stop loses nothing the ring still holds. Ticks do not keep the plugin running:
//! after the idle stop, what a run prints waits in the ring (`logRingMiB`) until the plugin
//! starts again, and what the ring dropped meanwhile is said in the log.

use crate::core::{Core, RUN_API, ask, now_ms};
use crate::history::{self, History, Keep, has_ended};
use crate::pieces::{pieces, send_feed};
use crate::stored::{Logs, end_record, is_run_id};
use papote_plugin_sdk::Outbox;
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::path::PathBuf;

/// The view event carrying a run's new records.
pub const FEED: &str = "run.log";
/// The view event saying a run's log is stored to its end, `{ run, size }`.
pub const RUN_ENDED: &str = "run.ended";
/// The view event saying the history changed, `{ script? }`.
pub const HISTORY_CHANGED: &str = "history.changed";
/// The pump's timer.
pub const TIMER: &str = "pump";
/// How often the timer ticks (wiki: every 250 ms).
pub const EVERY_MS: u32 = 250;
/// What one read asks for (wiki: at most 48 KiB per run a tick).
pub const READ_BYTES: u64 = 48 * 1024;
/// Reads of one run a tick at most, to catch up after a pause.
const READS_PER_RUN: usize = 4;
/// Feed events a tick sends before it stops reading: four ticks a second stay under the 60
/// notices a second Papote takes.
const EVENTS_PER_TICK: usize = 12;
/// Ticks between two lists of the core's runs (4 s): new runs, agents' titles.
const LIST_EVERY: u64 = 16;
/// What the core's refusal of a request made outside any call says.
const NO_CALLER: &str = "answered only while the plugin serves";

/// Whether a run record is in a final state.
pub fn is_final(record: &Value) -> bool {
    matches!(record["state"].as_str(), Some("succeeded" | "failed" | "stopped"))
}

/// A run being stored: the core's cursor, and the bytes the ring dropped so far.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
struct Track {
    cursor: u64,
    dropped: u64,
}

/// The records noting `gap` bytes the ring dropped before they were stored (none when `gap` is
/// 0), moving `track` past them; `first_ts` stamps the note.
fn gap_records(gap: u64, first_ts: Option<u64>, track: &mut Track) -> Vec<Value> {
    if gap == 0 {
        return Vec::new();
    }
    // English: the note is stored and read by any view, which has no words for it.
    let mut line =
        json!({ "text": format!("{gap} bytes were not kept: the run printed more than the live buffer holds before they were stored"), "stream": "system" });
    if let Some(ts) = first_ts {
        line["ts"] = json!(ts);
    }
    let close = json!({ "c": track.cursor, "close": true });
    track.cursor += gap;
    track.dropped += gap;
    vec![close, json!({ "c": track.cursor, "lines": [line] })]
}

/// What reading one run did.
enum Step {
    /// More may come.
    Open,
    /// Stored to its end, with its final record.
    Ended(Value),
}

pub struct Pump {
    pub logs: Logs,
    pub history: History,
    keep: Keep,
    tracks: BTreeMap<String, Track>,
    ticking: bool,
    ticks: u64,
    /// The first list of the core's runs was made: the history is in step with it.
    reconciled: bool,
    /// The core refused a tick's request: the timer stays off for the life of the component.
    ticks_refused: bool,
    /// The last list of the core's runs failed (logged once until one succeeds).
    list_failing: bool,
    /// Each run of the core as the pump last listed or read it, until the core forgets it: what a
    /// view that may not ask the core (the Dashboard's lent panel) reads ([`Pump::live_runs`]).
    live: BTreeMap<String, Value>,
}

impl Pump {
    pub fn new(data: impl Into<PathBuf>) -> Pump {
        let data = data.into();
        Pump {
            logs: Logs::new(&data),
            history: History::new(&data),
            keep: Keep::default(),
            tracks: BTreeMap::new(),
            ticking: false,
            ticks: 0,
            reconciled: false,
            ticks_refused: false,
            list_failing: false,
            live: BTreeMap::new(),
        }
    }

    /// The core's runs as the pump last listed or read them, with no request to the core.
    pub fn live_runs(&self) -> impl Iterator<Item = &Value> {
        self.live.values()
    }

    /// A run record of the core a call received (a stop's answer): kept while the run is
    /// tracked, so a view reading [`Pump::live_runs`] sees it at once.
    pub fn note(&mut self, record: &Value) {
        if let Some(id) = record["id"].as_str().filter(|id| self.tracks.contains_key(*id)) {
            self.live.insert(id.to_owned(), record.clone());
        }
    }

    /// New settings: the rotation applied at once.
    pub fn set_keep(&mut self, keep: Keep, out: &mut Outbox) {
        self.keep = keep;
        self.rotate(out);
    }

    /// Sets the timer, unless it runs or the core refused its ticks; a tick with nothing to do
    /// stops it.
    pub fn arm(&mut self, out: &mut Outbox) {
        if !self.ticks_refused && !self.ticking {
            out.every(TIMER, EVERY_MS);
            self.ticking = true;
        }
    }

    /// Starts storing `run` (a record of the core: a run just started), and sets the timer.
    pub fn track(&mut self, core: &mut dyn Core, run: &Value, out: &mut Outbox) {
        self.see(core, run, out);
        self.arm(out);
    }

    /// Whether `run` is being stored.
    pub fn is_tracked(&self, run: &str) -> bool {
        self.tracks.contains_key(run)
    }

    /// Stops storing `run` (the core forgot it).
    pub fn untrack(&mut self, run: &str) {
        self.tracks.remove(run);
        self.live.remove(run);
    }

    /// A run of the core: added to the history when new, its owner's title kept up to date, and
    /// tracked when its log is not stored to its end.
    fn see(&mut self, core: &mut dyn Core, run: &Value, out: &mut Outbox) {
        let mut runs = self.history.read();
        if self.see_in(core, run, &mut runs) {
            self.write_history(&runs, run["script"].as_str(), out);
        }
    }

    /// [`Pump::see`] on the history `runs`, read once for a whole list: whether it changed.
    fn see_in(&mut self, core: &mut dyn Core, run: &Value, runs: &mut Vec<Value>) -> bool {
        let Some(id) = run["id"].as_str().filter(|id| is_run_id(id)) else { return false };
        self.live.insert(id.to_owned(), run.clone());
        let tracked = self.tracks.contains_key(id);
        // A tracked run only takes an agent's conversation title as the core gives it now.
        let owner_news = if tracked { !run["owner"]["title"].is_null() } else { !run["owner"].is_null() };
        let changed = match runs.iter_mut().find(|r| r["id"] == id) {
            Some(r) if r["owner"] != run["owner"] && owner_news => {
                r["owner"] = run["owner"].clone();
                true
            }
            Some(_) => false,
            None if tracked => false,
            None => {
                runs.push(history::record_of(run));
                true
            }
        };
        if tracked {
            return changed;
        }
        match self.logs.resume(id) {
            Ok(r) if r.ended => self.forget(core, id),
            Ok(r) => {
                let dropped = runs.iter().find(|h| h["id"] == id).and_then(|h| h["dropped"].as_u64()).unwrap_or(0);
                self.tracks.insert(id.to_owned(), Track { cursor: r.cursor, dropped });
            }
            Err(why) => eprintln!("runner: the stored log of {id} cannot be resumed: {why}"),
        }
        changed
    }

    /// A tick: lists the core's runs now and then, stores what each tracked run printed, and
    /// stops the timer once nothing is left to store.
    pub fn tick(&mut self, core: &mut dyn Core, out: &mut Outbox) {
        let listed = if !self.reconciled || self.ticks.is_multiple_of(LIST_EVERY) { self.list(core, out) } else { Ok(()) };
        match listed {
            Err(why) if why.contains(NO_CALLER) => return self.refused(&why, out),
            // Any other failure is passing: the tracked runs are still read, and the list is
            // made again at the next tick (every tick until the first list is made).
            Err(why) if !self.list_failing => {
                eprintln!("runner: the core's runs could not be listed; the timer tries again: {why}");
                self.list_failing = true;
            }
            Err(_) => {}
            Ok(()) => self.list_failing = false,
        }
        if !self.list_failing {
            self.ticks += 1;
        }
        let mut events = 0;
        let ids: Vec<String> = self.tracks.keys().cloned().collect();
        for id in ids {
            if events >= EVENTS_PER_TICK {
                break;
            }
            if let Err(why) = self.read(core, &id, &mut events, out) {
                if why.contains(NO_CALLER) {
                    return self.refused(&why, out);
                }
                // The core does not have it any more (deleted, or forgotten elsewhere).
                eprintln!("runner: the log of {id} could not be read: {why}");
                self.tracks.remove(&id);
            }
        }
        if self.reconciled && self.tracks.is_empty() {
            out.stop_timer(TIMER);
            self.ticking = false;
        }
    }

    /// The core refuses a tick's requests: the timer stops for the life of the component.
    fn refused(&mut self, why: &str, out: &mut Outbox) {
        eprintln!("runner: the core does not let the timer read runs, so logs are stored only while a view calls: {why}");
        self.ticks_refused = true;
        out.stop_timer(TIMER);
        self.ticking = false;
    }

    /// Lists the core's runs: each seen ([`Pump::see`]); at the first list, a run the history
    /// holds with no end that the core no longer has ended when Papote restarted.
    fn list(&mut self, core: &mut dyn Core, out: &mut Outbox) -> Result<(), String> {
        let answer = ask(core, "run.list", &json!({ "v": RUN_API }))?;
        let runs = answer["runs"].as_array().cloned().unwrap_or_default();
        let mut history = self.history.read();
        let mut changed = false;
        for run in &runs {
            changed |= self.see_in(core, run, &mut history);
        }
        if changed {
            self.write_history(&history, None, out);
        }
        if !self.reconciled {
            self.reconciled = true;
            let held: Vec<&str> = runs.iter().filter_map(|r| r["id"].as_str()).collect();
            self.end_lost(&held, out);
        }
        Ok(())
    }

    /// Ends the history's open runs the core does not hold: ended when Papote restarted.
    fn end_lost(&mut self, held: &[&str], out: &mut Outbox) {
        let mut runs = self.history.read();
        let mut changed = false;
        for r in runs.iter_mut().filter(|r| !has_ended(r)) {
            let id = r["id"].as_str().unwrap_or_default().to_owned();
            if held.contains(&id.as_str()) || self.tracks.contains_key(&id) {
                continue;
            }
            // The id is read back from history.json: it names a file only when it is a run id.
            let file = is_run_id(&id);
            let (last, _) = if file { self.logs.last_records(&id).unwrap_or_default() } else { Default::default() };
            let ended_at = last.iter().rev().find_map(|x| x["ts"].as_u64().or_else(|| x["lines"][0]["ts"].as_u64())).or_else(|| r["startedAt"].as_u64());
            let cursor = last.iter().rev().find_map(|x| x["c"].as_u64()).unwrap_or(0);
            let mut end = json!({ "state": "stopped", "endedOnRestart": true });
            if let Some(at) = ended_at {
                end["endedAt"] = json!(at);
                r["endedAt"] = json!(at);
            }
            if file && let Err(why) = self.logs.append(&id, &[json!({ "c": cursor, "close": true }), json!({ "c": cursor, "end": end })]) {
                eprintln!("runner: {why}");
            }
            r["state"] = json!("stopped");
            r["endedOnRestart"] = json!(true);
            r["logSize"] = json!(if file { self.logs.size(&id) } else { 0 });
            changed = true;
        }
        if changed {
            self.write_history(&runs, None, out);
            self.rotate(out);
        }
    }

    /// Stores `run` to its end now, after listing the core's runs if it is not tracked yet (a
    /// run started since the last list): what an agent's `read_run` does before reading the file.
    pub fn follow(&mut self, core: &mut dyn Core, run: &str, out: &mut Outbox) -> Result<(), String> {
        if !self.tracks.contains_key(run) {
            self.list(core, out)?;
        }
        self.catch_up(core, run, out)
    }

    /// Stores `run` to its end now, as a tick would (a view's call asks before reading its file).
    pub fn catch_up(&mut self, core: &mut dyn Core, run: &str, out: &mut Outbox) -> Result<(), String> {
        let mut events = 0;
        for _ in 0..16 {
            if !self.tracks.contains_key(run) {
                break;
            }
            let before = events;
            self.read(core, run, &mut events, out)?;
            if events == before {
                break;
            }
        }
        Ok(())
    }

    /// Reads `id` from the core up to [`READS_PER_RUN`] times: stores and sends each read, and
    /// ends the run once its final record is read to its end.
    fn read(&mut self, core: &mut dyn Core, id: &str, events: &mut usize, out: &mut Outbox) -> Result<(), String> {
        for _ in 0..READS_PER_RUN {
            let mut track = self.tracks.get(id).copied().unwrap_or_default();
            let read = ask(core, "run.read", &json!({ "v": RUN_API, "run": id, "cursor": track.cursor, "maxBytes": READ_BYTES }))?;
            let record = read["run"].clone();
            if record["id"] == id {
                self.live.insert(id.to_owned(), record.clone());
            }
            let chunks = read["chunks"].as_array().map(Vec::as_slice).unwrap_or_default();
            let gap = read["dropped"].as_u64().unwrap_or(0);
            let mut records = gap_records(gap, chunks.first().and_then(|c| c["ts"].as_u64()), &mut track);
            for p in pieces(chunks, track.cursor) {
                records.push(json!({ "c": p.end, "stream": p.stream, "ts": p.ts, "text": p.text }));
            }
            track.cursor = read["cursor"].as_u64().unwrap_or(track.cursor).max(track.cursor);
            let step = if is_final(&record) && track.cursor >= record["logBytes"].as_u64().unwrap_or(0) {
                records.push(json!({ "c": track.cursor, "close": true }));
                records.push(end_record(track.cursor, &record));
                Step::Ended(record)
            } else {
                Step::Open
            };
            let read_nothing = chunks.is_empty() && gap == 0;
            if !records.is_empty() {
                let (at, _) = self.logs.append(id, &records)?;
                *events += send_feed(out, id, at, &records);
            }
            self.tracks.insert(id.to_owned(), track);
            match step {
                Step::Ended(record) => {
                    self.end(core, id, &record, track, out);
                    return Ok(());
                }
                Step::Open if read_nothing || *events >= EVENTS_PER_TICK => return Ok(()),
                Step::Open => {}
            }
        }
        Ok(())
    }

    /// `id` is stored to its end: its history record ended, the rotation applied, the core asked
    /// to forget it.
    fn end(&mut self, core: &mut dyn Core, id: &str, record: &Value, track: Track, out: &mut Outbox) {
        let mut runs = self.history.read();
        if !runs.iter().any(|r| r["id"] == id) {
            runs.push(history::record_of(record));
        }
        let size = self.logs.size(id);
        if let Some(r) = runs.iter_mut().find(|r| r["id"] == id) {
            for key in ["state", "endedAt", "exitCode"] {
                r[key] = record[key].clone();
            }
            if r["endedAt"].is_null() {
                r["endedAt"] = json!(now_ms());
            }
            r["bytes"] = json!(record["logBytes"].as_u64().unwrap_or(track.cursor));
            r["dropped"] = json!(track.dropped.max(record["dropped"].as_u64().unwrap_or(0)));
            r["logSize"] = json!(size);
        }
        self.write_history(&runs, record["script"].as_str(), out);
        out.event(RUN_ENDED, json!({ "run": record, "size": size }));
        self.forget(core, id);
        self.rotate(out);
    }

    /// Asks the core to forget `id` (its log is stored) and stops tracking it.
    fn forget(&mut self, core: &mut dyn Core, id: &str) {
        self.untrack(id);
        if let Err(why) = ask(core, "run.forget", &json!({ "v": RUN_API, "run": id })) {
            eprintln!("runner: the core did not forget {id}, whose log is stored: {why}");
        }
    }

    /// Writes the history and tells the views.
    fn write_history(&self, runs: &[Value], script: Option<&str>, out: &mut Outbox) {
        if let Err(why) = self.history.write(runs) {
            eprintln!("runner: {why}");
        }
        out.event(HISTORY_CHANGED, json!({ "script": script }));
    }

    /// Applies the settings to the history and the stored logs ([`history::rotate`]).
    pub fn rotate(&mut self, out: &mut Outbox) {
        let mut runs = self.history.read();
        for r in runs.iter_mut().filter(|r| history::log_kept(r)) {
            // An id read back from history.json names a file only when it is a run id.
            let id = r["id"].as_str().filter(|id| is_run_id(id));
            r["logSize"] = json!(id.map_or(0, |id| self.logs.size(id)));
        }
        let rotated = history::rotate(&mut runs, self.keep, now_ms());
        if rotated.is_empty() {
            return;
        }
        for id in rotated.dropped.iter().chain(&rotated.logs_removed).filter(|id| is_run_id(id)) {
            if let Err(why) = self.logs.remove(id) {
                eprintln!("runner: {why}");
            }
        }
        self.write_history(&runs, None, out);
    }

    /// Removes the runs of the script whose name key is `key` from the history, with their
    /// stored logs (wiki: Runner plugin, Scripts: deleting a script). The count removed.
    pub fn remove_script(&mut self, key: &str, out: &mut Outbox) -> usize {
        let mut runs = self.history.read();
        let before = runs.len();
        runs.retain(|r| {
            let mine = r["script"].as_str().is_some_and(|s| crate::script::key_of(s) == key);
            if let Some(id) = r["id"].as_str().filter(|id| mine && is_run_id(id)) {
                self.tracks.remove(id);
                self.live.remove(id);
                if let Err(why) = self.logs.remove(id) {
                    eprintln!("runner: {why}");
                }
            }
            !mine
        });
        let removed = before - runs.len();
        if removed > 0 {
            self.write_history(&runs, None, out);
        }
        removed
    }

    /// **Delete log**: removes an ended run's stored log; its history row stays, marked removed.
    pub fn delete_log(&mut self, id: &str, out: &mut Outbox) -> Result<Value, String> {
        let mut runs = self.history.read();
        let r = runs.iter_mut().find(|r| r["id"] == id).ok_or_else(|| format!("there is no run {id} in the history"))?;
        if !has_ended(r) || self.tracks.contains_key(id) {
            return Err(format!("the run {id} is still running: its log is deleted once it has ended"));
        }
        self.logs.remove(id)?;
        r["log"] = json!("removed");
        r["logSize"] = json!(0);
        let script = r["script"].as_str().map(str::to_owned);
        self.write_history(&runs, script.as_deref(), out);
        Ok(json!({ "run": id }))
    }
}

#[cfg(test)]
#[path = "pump_tests.rs"]
mod tests;
