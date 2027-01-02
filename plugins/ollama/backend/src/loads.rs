//! Load, Unload and Delete, each within one deadline ([`Deadline`]): the host gives a handler
//! 15 s, so every request is given what remains of [`BUDGET_MS`], and the time after it is kept to
//! start a run and answer.
//!
//! - `model.load { name }` → `{ state: "loaded" | "loading" }`. `/api/generate` with no prompt
//!   loads a model (an embedding model, which does not generate, by `/api/embed` with no input).
//!   A load that outlasts its try would be lost when the request is dropped, so a model that
//!   generates is loaded again by `ollama run <name>` as a run of the core's ([`runs::LOAD`]):
//!   its stdin is empty (the core gives every run a null stdin), so it sends an empty prompt,
//!   which loads the model, and exits. The timer follows that run to its end (`follow.rs`). An
//!   embedding model cannot go through `ollama run` with no input: its slow load is a failure.
//! - `model.unload { name }`: `keep_alive: 0`; a load of it under way is stopped first.
//! - `model.delete { name }` → `{ removing }`: a load of it under way is stopped, the model
//!   unloaded when it is loaded, then `ollama rm`, followed by the timer.

use crate::api::{PS_URL, parse_ps};
use crate::handlers::{name_arg, ollama_error, timed_out};
use crate::host::{Answer, Host};
use crate::names;
use crate::plugin::{LIST_TOTAL, Load, Ollama, Watch};
use crate::runs;
use papote_plugin_sdk::{Outbox, RpcError};
use serde_json::{Value, json};
use std::time::Duration;

/// A handler's budget, ms: 3 s under the host's 15 s, to start a run and answer.
pub const BUDGET_MS: u64 = 12_000;
/// How long a load is tried before it is left to `ollama run`.
pub const LOAD_TOTAL: Duration = Duration::from_secs(8);
/// How long an unload may take.
const UNLOAD_TOTAL: Duration = Duration::from_secs(5);
/// The least a request is given: with less left, the action fails at once.
const LEAST: Duration = Duration::from_millis(500);

/// When a handler's requests must be done by.
pub struct Deadline {
    end: u64,
}

impl Deadline {
    pub fn new(host: &mut dyn Host) -> Deadline {
        Deadline {
            end: host.now_ms().saturating_add(BUDGET_MS),
        }
    }

    /// What the next request may take: `cap`, or less when less remains.
    pub fn within(&self, host: &mut dyn Host, cap: Duration) -> Result<Duration, RpcError> {
        let left = Duration::from_millis(self.end.saturating_sub(host.now_ms()));
        if left < LEAST {
            return Err(RpcError::failed(
                "Ollama answered too slowly for this to finish within 15 seconds: try again.",
            ));
        }
        Ok(cap.min(left))
    }
}

impl Ollama {
    /// `/api/generate` with `keep_alive`, or `/api/embed` for a model that does not generate,
    /// each within the deadline: the answer, and whether it came from `/api/embed`.
    fn keep(
        &mut self,
        name: &str,
        keep_alive: Option<u64>,
        deadline: &Deadline,
        cap: Duration,
    ) -> Result<(Answer, bool), RpcError> {
        let mut body = json!({ "model": name });
        if let Some(keep) = keep_alive {
            body["keep_alive"] = json!(keep);
        }
        let total = deadline.within(self.host.as_mut(), cap)?;
        let answer = self.host.post(&names::api("/api/generate"), &body, total);
        if let Ok((code, said)) = &answer
            && *code != 200
            && ollama_error(*code, said).contains("does not support generate")
        {
            let total = deadline.within(self.host.as_mut(), cap)?;
            return Ok((
                self.host.post(&names::api("/api/embed"), &body, total),
                true,
            ));
        }
        Ok((answer, false))
    }

    pub(crate) fn load(&mut self, params: &Value, out: &mut Outbox) -> Result<Value, RpcError> {
        let name = name_arg(params)?;
        let deadline = Deadline::new(self.host.as_mut());
        if self.removal.as_ref().is_some_and(|w| w.what == name) {
            return Err(RpcError::failed(format!("{name} is being deleted.")));
        }
        if self.loading.as_ref().is_some_and(|l| l.name == name) {
            return Ok(json!({ "state": "loading" }));
        }
        let total = deadline.within(self.host.as_mut(), LIST_TOTAL)?;
        self.local(&name, total)?;
        match self.keep(&name, None, &deadline, LOAD_TOTAL)? {
            (Ok((200, _)), _) => Ok(json!({ "state": "loaded" })),
            (Ok((code, body)), _) => Err(RpcError::failed(ollama_error(code, &body))),
            (Err(why), true) if timed_out(&why) => Err(RpcError::failed(format!(
                "{name} did not load within {} seconds, the longest this tab waits for an embedding model.",
                LOAD_TOTAL.as_secs()
            ))),
            (Err(why), false) if timed_out(&why) => self.load_by_run(name, out),
            (Err(why), _) => Err(RpcError::failed(why)),
        }
    }

    /// `ollama run <name>`, followed by the timer until it ends.
    fn load_by_run(&mut self, name: String, out: &mut Outbox) -> Result<Value, RpcError> {
        if let Some(other) = &self.loading {
            return Err(RpcError::failed(format!(
                "{} is loading: one slow load at a time. Load {name} again once it is loaded.",
                other.name
            )));
        }
        let record = runs::start(self.host.as_mut(), runs::LOAD, &["run", &name])
            .map_err(RpcError::failed)?;
        let run = record["id"]
            .as_str()
            .ok_or_else(|| RpcError::failed("The core answered no run."))?
            .to_owned();
        let now = self.host.now_ms();
        self.loading = Some(Load {
            name,
            run,
            since: now,
            seen: now,
        });
        self.follow(out);
        Ok(json!({ "state": "loading" }))
    }

    /// Stops the load of `name` under way, followed or left: an unload or a delete wins over it.
    fn stop_load(&mut self, name: &str) -> Result<(), RpcError> {
        for slot in [&mut self.loading, &mut self.left] {
            if let Some(load) = slot.take_if(|l| l.name == name) {
                if let Err(why) = runs::stop(self.host.as_mut(), &load.run) {
                    *slot = Some(load);
                    return Err(RpcError::failed(why));
                }
                runs::forget(self.host.as_mut(), &load.run);
            }
        }
        Ok(())
    }

    pub(crate) fn unload(&mut self, params: &Value, out: &mut Outbox) -> Result<Value, RpcError> {
        let name = name_arg(params)?;
        let deadline = Deadline::new(self.host.as_mut());
        let total = deadline.within(self.host.as_mut(), LIST_TOTAL)?;
        self.local(&name, total)?;
        self.stop_load(&name)?;
        self.unload_now(&name, &deadline)?;
        out.event("changed", Value::Null);
        Ok(json!({ "state": "unloaded" }))
    }

    fn unload_now(&mut self, name: &str, deadline: &Deadline) -> Result<(), RpcError> {
        match self.keep(name, Some(0), deadline, UNLOAD_TOTAL)?.0 {
            Ok((200, _)) => Ok(()),
            Ok((code, body)) => Err(RpcError::failed(ollama_error(code, &body))),
            Err(why) => Err(RpcError::failed(why)),
        }
    }

    pub(crate) fn delete(&mut self, params: &Value, out: &mut Outbox) -> Result<Value, RpcError> {
        let name = name_arg(params)?;
        let deadline = Deadline::new(self.host.as_mut());
        if self.removal.is_some() {
            return Err(RpcError::failed("A model is being deleted: one at a time."));
        }
        let total = deadline.within(self.host.as_mut(), LIST_TOTAL)?;
        self.local(&name, total)?;
        self.stop_load(&name)?;
        let total = deadline.within(self.host.as_mut(), LIST_TOTAL)?;
        let loaded = self
            .list_within(PS_URL, "/api/ps", parse_ps, total)
            .unwrap_or_default();
        if loaded.iter().any(|m| m["name"] == name.as_str()) {
            self.unload_now(&name, &deadline)?;
        }
        // Papote's HTTP has no DELETE: `ollama rm` asks Ollama to delete it.
        let record = runs::start(self.host.as_mut(), runs::REMOVE, &["rm", &name])
            .map_err(RpcError::failed)?;
        let since = self.host.now_ms();
        self.removal = Some(Watch {
            run: record["id"].as_str().unwrap_or_default().to_owned(),
            since,
            what: name.clone(),
        });
        self.follow(out);
        Ok(json!({ "removing": name }))
    }
}
