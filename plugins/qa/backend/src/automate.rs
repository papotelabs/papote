//! The automation **Run QA**, the backend's part: the core runs the QA agent and keeps the
//! approval; this backend
//! - **lists** the one automation `run-qa` for the core (`automation.sync`) at its first message
//!   and whenever a setting changes what it holds, never the same list twice, and again on a
//!   timer ([`RETRY`]) while the core refuses it;
//! - answers the core's `automation.current { key }` with the entry the settings make now, and
//!   `automation.finished`, which ends a run the agent left running and keeps the run's
//!   conversation and summary ([`Qa::finished`]);
//! - relays the core's `automation.changed` to the views as the event `automation { states }`;
//! - answers the views `automation` (the state of the run) and `stopRun`.
//!
//! Nothing here approves the automation or starts a run: that is the person's press.

use crate::model::{check_run_id, str_of};
use crate::plugin::Qa;
use crate::prompt::{self, Settings};
use papote_plugin_sdk::{Args, Outbox};
use serde_json::{Value, json};

/// The automation's key.
pub const KEY: &str = "run-qa";
const TITLE: &str = "Run QA";
const AGENT: &str = "qa.tester";
/// The timer that lists the automation again while the core refuses it.
pub const RETRY: &str = "automation.retry";
/// The first wait before that listing; it doubles at each try.
const RETRY_FIRST_MS: u32 = 30_000;
/// The most tries after one refusal; a view's call or a change of the settings lists again.
const RETRY_TRIES: u32 = 5;
/// The most characters of an agent's final text kept in a run.
const MAX_SUMMARY: usize = 8000;

type Done = Result<Value, String>;

/// The core's `automation.*` requests (`papote:plugin/automation`.`request` in the component),
/// answered only while the plugin is granted `capability:automation`.
pub trait Automations {
    fn request(&mut self, method: &str, params: &Value) -> Result<Value, String>;
}

/// No core: every request is refused (a native test that gives none).
pub struct NoCore;

impl Automations for NoCore {
    fn request(&mut self, method: &str, _params: &Value) -> Result<Value, String> {
        Err(format!("{method}: there is no core to ask"))
    }
}

/// What this backend last told the core, in memory: a component started again lists again.
#[derive(Default)]
pub struct Synced {
    /// A first message came (or the settings): the automation was listed.
    started: bool,
    /// The list last sent, taken or not: the same list is not sent twice.
    list: Option<Value>,
    /// Why the core did not take it (no grant, no agent).
    error: Option<String>,
    /// The entries the core refused, as it answered them.
    refused: Vec<Value>,
    /// The tries of [`RETRY`] since the core last took the list.
    retries: u32,
    retry_set: bool,
}

/// The automation as the core's `automation.sync` and `automation.current` hold it.
pub fn entry(settings: &Settings) -> Value {
    json!({
        "key": KEY,
        "title": TITLE,
        "prompt": prompt::prompt(settings),
        "agent": AGENT,
        "trigger": { "kind": "manual" },
    })
}

/// The state of [`KEY`] among the core's `states`.
fn state_of(states: Option<&Value>) -> Option<&Value> {
    states?.as_array()?.iter().find(|s| s["key"] == KEY)
}

fn cut(text: &str, max: usize) -> &str {
    text.char_indices()
        .nth(max)
        .map_or(text, |(end, _)| &text[..end])
}

impl Qa {
    /// At the first message, whatever it is: lists the automation.
    pub(crate) fn start(&mut self, out: &mut Outbox) {
        if !self.synced.started {
            self.sync(out);
        }
    }

    fn refused_now(&self) -> bool {
        self.synced.error.is_some() || !self.synced.refused.is_empty()
    }

    /// Sends the core the list of the one automation, unless it is the list last sent. What the
    /// core answers goes to the views.
    pub(crate) fn sync(&mut self, out: &mut Outbox) {
        self.synced.started = true;
        let list = json!([entry(&self.settings)]);
        if self.synced.list.as_ref() == Some(&list) {
            return;
        }
        let answer = self
            .automations
            .request("automation.sync", &json!({ "automations": list }));
        self.synced.list = Some(list);
        match answer {
            Ok(answer) => {
                self.synced.error = None;
                self.synced.refused = answer
                    .get("refused")
                    .and_then(Value::as_array)
                    .cloned()
                    .unwrap_or_default();
                let states = answer.get("states");
                out.event("automation", self.with_refused(states));
                self.adopt(states, out);
            }
            Err(why) => {
                eprintln!("qa: the core did not take the automation: {why}");
                self.synced.error = Some(why);
                self.synced.refused.clear();
            }
        }
        if self.refused_now() {
            self.set_retry(out);
        } else {
            self.synced.retries = 0;
            self.stop_retry(out);
        }
    }

    /// `{ states, refused? }`: the core's states with the entries it refused at the last listing.
    fn with_refused(&self, states: Option<&Value>) -> Value {
        let list = states.filter(|s| s.is_array()).cloned();
        let mut v = json!({ "states": list.unwrap_or_else(|| json!([])) });
        if !self.synced.refused.is_empty() {
            v["refused"] = json!(self.synced.refused);
        }
        v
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

    /// The tick of [`RETRY`]: the list again while the core has not taken it.
    pub(crate) fn retry(&mut self, out: &mut Outbox) {
        self.stop_retry(out);
        if self.refused_now() {
            self.synced.list = None;
            self.sync(out);
        }
    }

    /// The core's notification `automation.changed { states }`, relayed to the views.
    pub(crate) fn relay_changed(&mut self, params: &Value, out: &mut Outbox) {
        if let Some(states) = params.get("states").filter(|s| s.is_array()) {
            out.event("automation", json!({ "states": states }));
            self.adopt(Some(states), out);
        }
    }

    /// The states show the automation running in a conversation, and a QA run is running with
    /// none: the run keeps it, so the tab can link it.
    fn adopt(&self, states: Option<&Value>, out: &mut Outbox) {
        let Some(conversation) =
            state_of(states).and_then(|s| s["running"]["conversation"].as_str())
        else {
            return;
        };
        let linked = self.store.runs().and_then(|runs| {
            let free = runs
                .into_iter()
                .find(|r| str_of(r, "state") == "running" && r.get("conversation").is_none());
            let Some(mut run) = free else {
                return Ok(false);
            };
            run["conversation"] = json!(conversation);
            self.store.save_run(&run).map(|()| true)
        });
        match linked {
            Ok(true) => Self::changed(out),
            Ok(false) => {}
            Err(why) => eprintln!("qa: the run's conversation is not kept: {why}"),
        }
    }

    /// The core's request `automation.current { key }`, right before it launches a run: `{
    /// automation: <the entry the settings make now> }`, `null` for another key.
    pub(crate) fn current(&self, params: &Value) -> Done {
        let a = Args::new(params);
        a.only(&["key"])?;
        let entry = (a.string("key")? == KEY).then(|| entry(&self.settings));
        Ok(json!({ "automation": entry }))
    }

    /// The view's `automation`: `{ state, unavailable?, refused? }`, `state` being the core's state
    /// of the automation. A list the core did not take is sent again first.
    pub(crate) fn automation_view(&mut self, params: &Value, out: &mut Outbox) -> Done {
        Args::new(params).only(&[])?;
        if self.refused_now() {
            self.synced.list = None;
            self.sync(out);
        }
        if let Some(why) = &self.synced.error {
            return Ok(json!({ "state": null, "unavailable": why }));
        }
        let asked = self
            .automations
            .request("automation.state", &json!({ "keys": [KEY] }));
        let mut answer = match asked {
            Ok(answer) => {
                self.adopt(answer.get("states"), out);
                json!({ "state": state_of(answer.get("states")) })
            }
            Err(why) => json!({ "state": null, "unavailable": why }),
        };
        if let Some(refused) = self.synced.refused.first() {
            answer["refused"] = refused.clone();
        }
        Ok(answer)
    }

    /// Ends `run` in `state` now.
    fn end(&self, run: &mut Value, state: &str) -> Result<(), String> {
        run["state"] = json!(state);
        run["endedAt"] = json!((self.sources.now)());
        self.store.save_run(run)
    }

    /// The view's `stopRun { runId? }`: stops the automation's run, then ends the QA run `runId`
    /// as `stopped` when it is still running. `{ run, stoppedAutomation }`; a core that cannot
    /// stop is not fatal, the run is ended all the same.
    pub(crate) fn stop_run(&mut self, params: &Value, out: &mut Outbox) -> Done {
        let a = Args::new(params);
        a.only(&["runId"])?;
        let run_id = a.opt_string("runId")?;
        if let Some(id) = run_id {
            check_run_id(id)?;
        }
        let stopped = match self
            .automations
            .request("automation.stop", &json!({ "key": KEY }))
        {
            Ok(answer) => answer.get("stopped").and_then(Value::as_bool) == Some(true),
            Err(why) => {
                eprintln!("qa: the core did not stop the automation: {why}");
                false
            }
        };
        let run = match run_id {
            None => Value::Null,
            Some(id) => {
                let mut run = self.store.run(id)?;
                if str_of(&run, "state") == "running" {
                    self.end(&mut run, "stopped")?;
                }
                run
            }
        };
        Self::changed(out);
        Ok(json!({ "run": run, "stoppedAutomation": stopped }))
    }

    /// The core's request `automation.finished { key, run, conversation, ok, text?, error? }`: the
    /// agent's run ended. A QA run still running is ended (`stopped` after a stop, else
    /// `failed`); the newest run, the one that was running if any, keeps the conversation and,
    /// when the run went well, the agent's final text as its summary. `{ written: true }`.
    pub(crate) fn finished(&mut self, params: &Value, out: &mut Outbox) -> Done {
        let a = Args::new(params);
        if a.string("key")? != KEY {
            return Ok(json!({ "written": true, "dropped": true }));
        }
        let ok = params.get("ok").and_then(Value::as_bool) == Some(true);
        let error = a.opt_string("error").ok().flatten();
        let runs = match self.store.runs() {
            Ok(runs) => runs,
            Err(why) => return Ok(json!({ "error": why })),
        };
        let pick = runs
            .iter()
            .position(|r| str_of(r, "state") == "running")
            .or(if runs.is_empty() { None } else { Some(0) });
        let Some(mut run) = pick.map(|i| runs[i].clone()) else {
            return Ok(json!({ "written": true }));
        };
        if str_of(&run, "state") == "running" {
            let state = if error == Some("Stopped") {
                "stopped"
            } else {
                "failed"
            };
            if state == "failed" {
                run["note"] = json!(match (ok, error) {
                    (true, _) => "The agent ended without calling end_run.".to_owned(),
                    (false, Some(why)) => format!("The agent failed: {why}"),
                    (false, None) => "The agent failed.".to_owned(),
                });
            }
            run["state"] = json!(state);
            run["endedAt"] = json!((self.sources.now)());
        }
        if let Some(conversation) = a.opt_string("conversation").ok().flatten() {
            run["conversation"] = json!(conversation);
        }
        if ok && let Some(text) = a.opt_string("text").ok().flatten() {
            run["summary"] = json!(cut(text, MAX_SUMMARY));
        }
        match self.store.save_run(&run) {
            Ok(()) => {
                Self::changed(out);
                Ok(json!({ "written": true }))
            }
            Err(why) => Ok(json!({ "error": why })),
        }
    }
}
