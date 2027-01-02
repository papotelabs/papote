//! The follow timer (`follow`, every second while anything is followed): the download's progress,
//! `ollama serve` until Ollama answers (at most [`START_LIMIT_MS`]), a model whose load answered
//! late until `/api/ps` lists it (at most [`LOAD_LIMIT_MS`]), and `ollama rm` until it ends. Each
//! change is told to the open views: `download` (the download as `download.rs` draws it),
//! `changed` (read the state again) and `failed` `{ what, reason }` (a failure for a toast). A
//! download's end is also told in the bell, for a person who closed the tab: `notify` when it is
//! done, `notice` when it failed.

use crate::api::{self, PS_URL};
use crate::download::{self, End};
use crate::plugin::{FOLLOW, Ollama, Server};
use crate::runs;
use crate::text::{clean, cut};
use papote_plugin_sdk::Outbox;
use serde_json::{Value, json};
use std::time::Duration;

/// How long a start waits for Ollama to answer.
pub const START_LIMIT_MS: u64 = 30_000;
/// How long a load is waited for.
pub const LOAD_LIMIT_MS: u64 = 120_000;
/// How long a tick's question to Ollama may take.
const TICK_CHECK: Duration = Duration::from_secs(1);

impl Ollama {
    /// One tick; the timer stops once nothing is followed.
    pub(crate) fn tick(&mut self, out: &mut Outbox) {
        self.tick_download(out);
        let listed = if self.serve.is_some() || self.removal.is_some() {
            runs::list(self.host.as_mut()).ok()
        } else {
            None
        };
        self.tick_serve(listed.as_deref(), out);
        self.tick_loads(out);
        self.tick_removal(listed.as_deref(), out);
        if !self.busy() {
            self.following = false;
            out.stop_timer(FOLLOW);
        }
    }

    fn tick_download(&mut self, out: &mut Outbox) {
        let Some(d) = self.download.as_mut() else {
            return;
        };
        let end = d.tick(self.host.as_mut());
        out.event("download", d.to_json());
        let Some(end) = end else { return };
        let model = d.model.clone();
        let update = d.update;
        self.ended = Some(d.to_json());
        self.download = None;
        let _ = self.host.write_file(download::FILE, None);
        match end {
            End::Done => {
                let title = if update {
                    format!("{model} is up to date")
                } else {
                    format!("{model} downloaded")
                };
                out.notify_person(&title, Some("Conversations offer it once the providers are detected again: press Detect in Settings › Agents & models › Providers."), None);
            }
            End::Failed(why) => out.notice(&format!("Download of {model} failed"), Some(&why)),
            End::Cancelled => {}
        }
        out.event("changed", Value::Null);
    }

    fn failed(out: &mut Outbox, what: &str, reason: &str) {
        out.event("failed", json!({ "what": what, "reason": reason }));
        out.event("changed", Value::Null);
    }

    fn tick_serve(&mut self, listed: Option<&[Value]>, out: &mut Outbox) {
        let Some(watch) = &self.serve else { return };
        let (run, since) = (watch.run.clone(), watch.since);
        if matches!(self.server(TICK_CHECK), Server::Up(_)) {
            self.serve = None;
            out.event("changed", Value::Null);
            return;
        }
        let record = listed.and_then(|l| runs::by_id(l, &run));
        if let Some(record) = record.filter(|r| !runs::is_live(r)) {
            self.serve = None;
            let lines = self.last_lines(&run, record);
            runs::forget(self.host.as_mut(), &run);
            let reason = lines.map_or_else(
                || "ollama serve ended before it answered".to_owned(),
                |l| format!("ollama serve ended before it answered: {l}"),
            );
            Self::failed(out, "start", &reason);
        } else if self.host.now_ms().saturating_sub(since) >= START_LIMIT_MS {
            // A timer's tick may not stop a run: the next Start, the person's, stops this one first.
            self.serve = None;
            Self::failed(
                out,
                "start",
                "Ollama did not answer within 30 s; Start stops this try and starts it again",
            );
        }
    }

    fn tick_loads(&mut self, out: &mut Outbox) {
        if self.loads.is_empty() {
            return;
        }
        let Ok(loaded) = self.list(PS_URL, "/api/ps", api::parse_ps) else {
            return;
        };
        let now = self.host.now_ms();
        let before = self.loads.len();
        let mut late = Vec::new();
        self.loads.retain(|(name, since)| {
            if loaded.iter().any(|m| m["name"] == name.as_str()) {
                return false;
            }
            if now.saturating_sub(*since) >= LOAD_LIMIT_MS {
                late.push(name.clone());
                return false;
            }
            true
        });
        for name in late {
            Self::failed(
                out,
                "load",
                &format!("{name} did not load within 2 minutes"),
            );
        }
        if self.loads.len() != before {
            out.event("changed", Value::Null);
        }
    }

    fn tick_removal(&mut self, listed: Option<&[Value]>, out: &mut Outbox) {
        let Some(watch) = &self.removal else { return };
        let (run, name) = (watch.run.clone(), watch.what.clone());
        let Some(record) = listed.and_then(|l| runs::by_id(l, &run)) else {
            // Listed and gone: nothing more to wait for.
            if listed.is_some() {
                self.removal = None;
                out.event("changed", Value::Null);
            }
            return;
        };
        if runs::is_live(record) {
            return;
        }
        self.removal = None;
        let lines = if record["state"] == "succeeded" {
            None
        } else {
            Some(self.last_lines(&run, record))
        };
        runs::forget(self.host.as_mut(), &run);
        match lines {
            None => out.event("changed", Value::Null),
            Some(lines) => Self::failed(
                out,
                "delete",
                &lines.map_or_else(
                    || format!("ollama rm {name} failed"),
                    |l| format!("ollama rm {name} failed: {l}"),
                ),
            ),
        }
    }

    /// The last line a run printed, cleaned, for why it ended.
    fn last_lines(&mut self, run: &str, record: &Value) -> Option<String> {
        let end = record["logBytes"].as_u64().unwrap_or(0);
        let read = runs::read(self.host.as_mut(), run, end.saturating_sub(2048), 2048).ok()?;
        let text = crate::text::strip_terminal(&runs::text_of(&read));
        text.lines()
            .map(clean)
            .rfind(|l| !l.is_empty())
            .map(|l| cut(l.trim_start_matches("Error:").trim(), 300))
    }
}
