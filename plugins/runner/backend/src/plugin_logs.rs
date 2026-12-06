//! The handlers that read the stored logs and the history (wiki: Runner plugin, Logs and
//! history): `log` (a page of a run's stored log), `history` (a script's past runs) and `tail`
//! (a failed run's last error lines). **Delete log** is the pump's ([`crate::pump::Pump::delete_log`]).

use super::{Runner, is_live, is_of};
use crate::history::{as_run, log_kept};
use crate::script::key_of;
use crate::tail::{TAIL_BYTES, error_lines};
use papote_plugin_sdk::{Outbox, RpcError};
use serde_json::{Value, json};

impl Runner {
    /// A page of `run`'s stored log from `from` (a place a page or a feed event gave), or from
    /// the start of what a view shows ([`crate::stored::Logs::page`]): `{ run, state, from,
    /// next, size, skipped, records }`. `state` is `kept`, `removed` (rotation or **Delete
    /// log**: the history row stays) or `none` (nothing printed yet).
    pub(super) fn log(&mut self, run: &str, from: Option<u64>) -> Result<Value, RpcError> {
        let page = self.pump.logs.page(run, from).map_err(RpcError::failed)?;
        let Some(p) = page else {
            let removed = self.pump.history.read().iter().any(|r| r["id"] == run && !log_kept(r));
            let at = from.unwrap_or(0);
            let state = if removed { "removed" } else { "none" };
            return Ok(json!({ "run": run, "state": state, "from": at, "next": at, "size": 0, "skipped": 0, "records": [] }));
        };
        Ok(json!({ "run": run, "state": "kept", "from": p.from, "next": p.next, "size": p.size, "skipped": p.skipped, "records": p.records }))
    }

    /// The runs of the script named `name` (ignoring case), newest first: the history's, with the
    /// core's record for each run it still holds, and a live run not yet in the history.
    pub(super) fn history(&mut self, name: &str) -> Result<Value, RpcError> {
        let key = key_of(name);
        let held = self.runs().unwrap_or_default();
        let mut runs: Vec<Value> = self
            .pump
            .history
            .read()
            .iter()
            .filter(|r| is_of(r, &key))
            .map(|r| {
                let mut shown = as_run(r);
                if let Some(now) = held.iter().find(|h| h["id"] == r["id"]) {
                    for k in ["state", "pid", "endedAt", "exitCode", "logBytes", "dropped", "owner"] {
                        shown[k] = now[k].clone();
                    }
                }
                shown
            })
            .collect();
        let unseen: Vec<Value> = held.into_iter().filter(|h| is_of(h, &key) && is_live(h) && !runs.iter().any(|r| r["id"] == h["id"])).collect();
        for mut r in unseen {
            r["log"] = json!("kept");
            runs.push(r);
        }
        runs.sort_by_key(|r| std::cmp::Reverse(r["startedAt"].as_u64().unwrap_or(0)));
        Ok(json!({ "runs": runs }))
    }

    /// The last error lines of `run`, from the last [`TAIL_BYTES`] of its stored log, stored to
    /// its end first.
    pub(super) fn tail(&mut self, run: &str, out: &mut Outbox) -> Result<Value, RpcError> {
        if self.pump.is_tracked(run)
            && let Err(why) = self.pump.catch_up(self.core.as_mut(), run, out)
        {
            eprintln!("runner: the log of {run} was not stored to its end before its last lines were read: {why}");
        }
        let (records, more) = self.pump.logs.last_records(run).map_err(RpcError::failed)?;
        let mut chunks: Vec<Value> = Vec::new();
        let mut size = 0;
        let mut cut = more;
        for r in records.iter().rev().filter(|r| r["text"].is_string()) {
            let text = r["text"].as_str().unwrap_or_default();
            if size + text.len() as u64 > TAIL_BYTES {
                cut = true;
                break;
            }
            size += text.len() as u64;
            chunks.push(json!({ "stream": r["stream"], "text": text }));
        }
        chunks.reverse();
        let record = self.pump.history.read().into_iter().find(|r| r["id"] == run).map(|r| as_run(&r));
        Ok(json!({ "run": record, "lines": error_lines(&chunks, cut) }))
    }
}
