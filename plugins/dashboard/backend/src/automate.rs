//! Automated notes, the backend's part (wiki: Automated notes): the core runs the agents and
//! keeps the schedule and the approvals; this backend
//! - **lists** every automated note of the file for it (`automation.sync`), at its start and
//!   after every change to `dashboards.json` it makes or notices ([`Dashboard::sync`]), again on
//!   a timer while the core has not taken them all ([`RETRY`]), and at each listing deletes the
//!   output files whose panel is gone or no longer automated;
//! - **writes each run's output** when the core sends `automation.finished`
//!   ([`Dashboard::finished`]), never `dashboards.json`, then tells the views `output { panel }`;
//! - **relays** the core's `automation.changed` to the views as `automation { states }`, and
//!   answers them `outputs.read`, `automation.state` and `automation.stop`.
//!
//! Nothing here approves an automation or starts a run: that is the person's press, sent by the
//! shell to the server.

use crate::model::{self, Book, automation};
use crate::outputs::{self, Kept};
use crate::plugin::{Dashboard, NoCore};
use crate::store::{self, Loaded};
use papote_plugin_sdk::{Args, Outbox};
use serde_json::{Map, Value, json};
use std::collections::HashSet;

/// The core's `automation.*` requests (`papote:plugin/automation`.`request` in the component),
/// answered only while the plugin is granted `capability:automation`.
pub trait Automations {
    fn request(&mut self, method: &str, params: &Value) -> Result<Value, String>;
}

impl Automations for NoCore {
    fn request(&mut self, method: &str, _params: &Value) -> Result<Value, String> {
        Err(format!("{method}: there is no core to ask"))
    }
}

/// The timer that lists the automations again shortly after a run's end showed the file changed.
pub const RESYNC: &str = "automation.resync";
const RESYNC_MS: u32 = 200;
/// The timer that lists the automations again, with no view open, while the core has not taken
/// them all (no grant yet, an agent not there yet): a note approved before is not left unlisted
/// until someone opens the Dashboard.
pub const RETRY: &str = "automation.retry";
/// The first wait before that listing; it doubles at each try.
const RETRY_FIRST_MS: u32 = 30_000;
/// The most tries after one refusal; a view's refresh, a change of the file or a start of the
/// backend lists again past them.
const RETRY_TRIES: u32 = 5;
/// The most one `outputs.read` answers, as JSON bytes: an answer line holds 4 MiB.
const MAX_ANSWER: usize = 3 * 1024 * 1024 + 512 * 1024;

/// What this backend last told the core, kept in memory: a component started again lists again.
#[derive(Default)]
pub struct Synced {
    /// A first message came: the automations were listed, or the file could not be read.
    started: bool,
    /// The version of `dashboards.json` last listed.
    seen: Option<String>,
    /// The list last sent, taken or not: the same list is not sent twice.
    list: Option<Vec<Value>>,
    /// Why the core did not take it (the grant is missing, the agents could not be read).
    error: Option<String>,
    /// The entries the core refused alone, as it answered them.
    refused: Vec<Value>,
    /// The list was sent during the message being handled: it is not sent twice in one.
    sent_now: bool,
    /// The settings that came with this message listed the automations: [`Dashboard::start`],
    /// called next for the message itself, keeps `sent_now`.
    carried: bool,
    /// The tries of [`RETRY`] since the core last took the whole list.
    retries: u32,
    /// Whether [`RETRY`] is set.
    retry_set: bool,
    /// The file could not be read the last time the automations were to be listed.
    unread: bool,
}

/// The panel ids of `key`, a list.
fn ids<'a>(args: Args<'a>, key: &str) -> Result<Option<Vec<&'a str>>, String> {
    let Some(v) = args.get(key) else { return Ok(None) };
    let bad = || format!("{key} is a list of panel ids");
    let list = v.as_array().ok_or_else(bad)?;
    list.iter()
        .map(|v| v.as_str().filter(|id| model::is_id(id, 'p')).ok_or_else(bad))
        .collect::<Result<Vec<_>, _>>()
        .map(Some)
}

impl Dashboard {
    /// At the first message, whatever it is (the core wakes a plugin granted automations at its
    /// own start, and expects their list then): lists the automations.
    pub(crate) fn start(&mut self, out: &mut Outbox) {
        if !std::mem::take(&mut self.synced.carried) {
            self.synced.sent_now = false;
        }
        if !self.synced.started {
            self.synced.started = true;
            self.look(out);
        }
    }

    /// Reads the file and lists its automations if it is not the one last listed. A file that
    /// could not be read is read again on [`RETRY`], the core keeping what it had meanwhile.
    pub(crate) fn look(&mut self, out: &mut Outbox) {
        match self.store.load() {
            Ok(loaded) => self.notice(&loaded, out),
            Err(why) => {
                eprintln!("dashboard: automations not listed: {why}");
                self.unread(out);
            }
        }
    }

    /// The file could not be read to list the automations: tried again on [`RETRY`].
    fn unread(&mut self, out: &mut Outbox) {
        self.synced.unread = true;
        self.set_retry(out);
    }

    /// Lists the automations of a file just read when it changed since the last listing (a pull,
    /// a hand edit). An unreadable file lists nothing and removes nothing: the core keeps what it
    /// had.
    pub(crate) fn notice(&mut self, loaded: &Loaded, out: &mut Outbox) {
        if self.synced.seen.as_deref() == Some(loaded.version()) {
            return;
        }
        self.list_read(loaded, out);
    }

    /// Lists the automations of a file just read, whether or not it changed.
    fn list_read(&mut self, loaded: &Loaded, out: &mut Outbox) {
        match loaded {
            Loaded::Missing => self.sync(&Book::first(), store::NO_FILE, out),
            Loaded::Read { book, version } => self.sync(book, version, out),
            Loaded::Unreadable { .. } => self.unread(out),
        }
    }

    /// Sends the list again though the file did not change: what goes with each entry did (the
    /// output limit), or the core did not take it the last time.
    pub(crate) fn list_again(&mut self, out: &mut Outbox) {
        self.synced.started = true;
        self.synced.seen = None;
        self.synced.list = None;
        self.look(out);
    }

    /// The settings came (before the message they came with is handled, or alone): a listing
    /// they made counts for that message.
    pub(crate) fn settings_listed(&mut self) {
        self.synced.carried = self.synced.sent_now;
    }

    /// Whether the core did not take the whole last list: it refused it (no grant), or refused
    /// entries of it (an agent not there yet). Such a list is sent again on a refresh, though it
    /// did not change, unless it was just sent; a list taken whole is not.
    fn retry_due(&self) -> bool {
        !self.synced.sent_now && (self.synced.error.is_some() || !self.synced.refused.is_empty())
    }

    /// A refresh of the view (`dashboards.read`, the file just read as `loaded`): lists the
    /// automations when the file changed, and again when the core did not take them all.
    pub(crate) fn refresh(&mut self, loaded: &Loaded, out: &mut Outbox) {
        if self.retry_due() {
            self.synced.list = None;
            self.list_read(loaded, out);
        } else {
            self.notice(loaded, out);
        }
    }

    /// `book` is the file now, of `version`: deletes the output files whose panel is gone or no
    /// longer automated, then sends the core the whole list of automated notes, unless it is the
    /// list last sent. The states it answers go to the views.
    pub(crate) fn sync(&mut self, book: &Book, version: &str, out: &mut Outbox) {
        self.synced.seen = Some(version.to_owned());
        self.synced.unread = false;
        let entries = automation::entries(book, self.limits.max_output_kb);
        let keep: HashSet<&str> = entries.iter().filter_map(|e| e["key"].as_str()).collect();
        // A view showing a deleted output reads it again, and forgets it.
        for panel in self.outputs.sweep(&keep) {
            out.event("output", json!({ "panel": panel }));
        }
        if self.synced.list.as_ref() == Some(&entries) {
            return;
        }
        let answer = self.automations.request("automation.sync", &json!({ "automations": entries }));
        self.synced.list = Some(entries);
        self.synced.sent_now = true;
        match answer {
            Ok(answer) => {
                self.synced.error = None;
                self.synced.refused = answer.get("refused").and_then(Value::as_array).cloned().unwrap_or_default();
                let states = self.with_refused(answer.get("states"));
                out.event("automation", states);
            }
            Err(why) => {
                eprintln!("dashboard: the core did not take the automations: {why}");
                self.synced.error = Some(why);
                self.synced.refused.clear();
            }
        }
        if self.synced.error.is_some() || !self.synced.refused.is_empty() {
            self.set_retry(out);
        } else {
            self.synced.retries = 0;
            self.stop_retry(out);
        }
    }

    /// Sets [`RETRY`] for the next try, each waiting twice the last; none past [`RETRY_TRIES`].
    fn set_retry(&mut self, out: &mut Outbox) {
        self.stop_retry(out);
        if self.synced.retries >= RETRY_TRIES {
            return;
        }
        let wait = RETRY_FIRST_MS.saturating_mul(1 << self.synced.retries);
        self.synced.retries += 1;
        out.every(RETRY, wait);
        self.synced.retry_set = true;
    }

    fn stop_retry(&mut self, out: &mut Outbox) {
        if std::mem::take(&mut self.synced.retry_set) {
            out.stop_timer(RETRY);
        }
    }

    /// The tick of [`RETRY`]: the list again, though the file did not change, while the core
    /// has not taken it all or the file could not be read; a listing refused again, or a file
    /// still unreadable, sets the next try.
    pub(crate) fn retry(&mut self, out: &mut Outbox) {
        self.stop_retry(out);
        if self.synced.unread || self.synced.error.is_some() || !self.synced.refused.is_empty() {
            self.list_again(out);
        }
    }

    /// `{ states, refused? }`: the core's states with the entries it refused at the last listing.
    fn with_refused(&self, states: Option<&Value>) -> Value {
        let mut v = json!({ "states": states.filter(|s| s.is_array()).cloned().unwrap_or_else(|| json!([])) });
        if !self.synced.refused.is_empty() {
            v["refused"] = json!(self.synced.refused);
        }
        v
    }

    /// The core's notification `automation.changed { states }` (some keys' states, after each
    /// change of them), relayed to the views.
    pub(crate) fn changed(&mut self, params: &Value, out: &mut Outbox) {
        if let Some(states) = params.get("states").filter(|s| s.is_array()) {
            out.event("automation", json!({ "states": states }));
        }
    }

    /// The tick of [`RESYNC`]: once.
    pub(crate) fn resync(&mut self, out: &mut Outbox) {
        out.stop_timer(RESYNC);
        self.look(out);
    }

    /// The core's request `automation.current { key }`, right before it launches a run: the
    /// entry of `key` as `dashboards.json` holds it **now**, exactly as `automation.sync` sends
    /// it, `{ automation: <entry> | null }`; `null` when the panel is gone, is no Note, is not
    /// automated, or the file cannot be read. A list that differs from the one last sent is sent
    /// again once this is answered, never while the core waits.
    pub(crate) fn current(&mut self, args: Args, out: &mut Outbox) -> Result<Value, String> {
        args.only(&["key"])?;
        let key = args.string("key")?;
        let book = match self.store.load() {
            Ok(Loaded::Read { book, .. }) => book,
            Ok(Loaded::Missing) => Book::first(),
            Ok(Loaded::Unreadable { reason, .. }) => {
                eprintln!("dashboard: automation.current {key}: the file cannot be read: {reason}");
                return Ok(json!({ "automation": null }));
            }
            Err(why) => {
                eprintln!("dashboard: automation.current {key}: {why}");
                return Ok(json!({ "automation": null }));
            }
        };
        if self.synced.list.as_ref() != Some(&automation::entries(&book, self.limits.max_output_kb)) {
            out.every(RESYNC, RESYNC_MS);
        }
        let entry = book
            .locate(key)
            .ok()
            .and_then(|(d, p)| automation::entry(&book.dashboards[d].panels[p], self.limits.max_output_kb));
        Ok(json!({ "automation": entry }))
    }

    /// The core's request `automation.finished { key, run, conversation, ok, text?, error?,
    /// hash? }`: a run ended (`hash`: the definition it ran). Answers `{ written: true }` once
    /// the output file is written, `{ written: true, dropped: true }` when the note was removed,
    /// made manual, or given another automation (its hash is not `hash`) during the run (nothing
    /// is written), else `{ error }`, which fails the run: the note keeps its text. A core that
    /// sends no `hash` has its output kept whatever the automation is now.
    pub(crate) fn finished(&mut self, args: Args, out: &mut Outbox) -> Result<Value, String> {
        args.only(&["key", "run", "conversation", "ok", "text", "error", "hash"])?;
        let (key, run) = (args.string("key")?, args.string("run")?);
        if !args.flag("ok")? {
            return Ok(json!({ "error": args.opt_string("error")?.unwrap_or("The run failed") }));
        }
        // The file as it is now: a run takes minutes, and no version is held across it.
        let loaded = self.store.load()?;
        if self.synced.seen.as_deref() != Some(loaded.version()) {
            // Changed outside: listed again once this is answered, never while the core waits.
            out.every(RESYNC, RESYNC_MS);
        }
        let book = match loaded {
            Loaded::Missing => Book::first(),
            Loaded::Read { book, .. } => book,
            Loaded::Unreadable { reason, .. } => {
                return Ok(json!({ "error": format!("The dashboards file cannot be read ({reason}): the output is not kept") }));
            }
        };
        let ran = args.opt_string("hash")?;
        let current = book.locate(key).ok().and_then(|(d, p)| book.dashboards[d].panels[p].automation());
        let same = current.is_some_and(|a| ran.is_none_or(|ran| automation::hash(a) == ran));
        if !same {
            return Ok(json!({ "written": true, "dropped": true }));
        }
        let text = args.opt_string("text")?.unwrap_or_default();
        if text.trim().is_empty() {
            return Ok(json!({ "error": "The agent answered nothing" }));
        }
        match self.outputs.write(key, text, Some(run), &outputs::now(), self.limits.max_output_kb) {
            Ok(()) => {
                out.event("output", json!({ "panel": key }));
                Ok(json!({ "written": true }))
            }
            Err(why) => Ok(json!({ "error": why })),
        }
    }

    /// `outputs.read { panels }`: this computer's last output of each, `{ outputs: { <id>:
    /// { text, writtenAt } | { unreadable: true } } }`; a panel with none is left out. Past
    /// [`MAX_ANSWER`], the panels left are named in `later`, to ask again.
    pub(crate) fn outputs_read(&mut self, args: Args) -> Result<Value, String> {
        args.only(&["panels"])?;
        let panels = ids(args, "panels")?.ok_or("panels is required")?;
        let (mut found, mut later, mut used) = (Map::new(), Vec::new(), 0);
        for id in panels {
            if found.contains_key(id) {
                continue;
            }
            // Read under the most any output may be, not the setting now: one written under a
            // higher limit is still the panel's last output.
            let entry = match self.outputs.read(id, outputs::MAX_OUTPUT_KB) {
                Kept::Missing => continue,
                Kept::Read(output) => json!({ "text": output.text, "writtenAt": output.written_at }),
                Kept::Unreadable(why) => {
                    eprintln!("dashboard: the output of {id} cannot be read: {why}");
                    json!({ "unreadable": true })
                }
            };
            let size = entry.to_string().len();
            if used > 0 && used + size > MAX_ANSWER {
                later.push(id);
                continue;
            }
            used += size;
            found.insert(id.to_owned(), entry);
        }
        let mut answer = json!({ "outputs": found });
        if !later.is_empty() {
            answer["later"] = json!(later);
        }
        Ok(answer)
    }

    /// `automation.state { keys? }`, for the views: the core's states, `{ states, refused? }`.
    /// When the core did not take the whole last list (the grant or an agent came since?), it is
    /// sent again first; what the core still refuses whole is answered `{ states: [],
    /// unavailable: <why> }`, not an error.
    pub(crate) fn automation_state(&mut self, args: Args, out: &mut Outbox) -> Result<Value, String> {
        args.only(&["keys"])?;
        let keys = ids(args, "keys")?;
        if self.retry_due() {
            self.list_again(out);
        }
        if let Some(why) = &self.synced.error {
            return Ok(json!({ "states": [], "unavailable": why }));
        }
        let params = keys.map_or_else(|| json!({}), |keys| json!({ "keys": keys }));
        Ok(match self.automations.request("automation.state", &params) {
            Ok(answer) => self.with_refused(answer.get("states")),
            Err(why) => json!({ "states": [], "unavailable": why }),
        })
    }

    /// `automation.stop { key }`, for the views: stops the run going on, `{ stopped }`. It needs
    /// no press.
    pub(crate) fn automation_stop(&mut self, args: Args) -> Result<Value, String> {
        args.only(&["key"])?;
        let key = args.string("key")?;
        let answer = self.automations.request("automation.stop", &json!({ "key": key }))?;
        Ok(json!({ "stopped": answer.get("stopped").and_then(Value::as_bool) == Some(true) }))
    }
}

#[cfg(test)]
mod fresh_tests;
#[cfg(test)]
mod tests;
