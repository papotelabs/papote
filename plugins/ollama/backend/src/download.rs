//! A download followed: the `ollama pull` run the tab started, read on the plugin's timer. Each
//! tick reads what the run printed since the last (`run.read`, at most [`READ_BYTES`]; a log far
//! ahead, after the component was started again, is read from near its end), works out how far it
//! is against the layers' sizes the registry gave, and tells the tray (a background activity)
//! and the open views (`view.event` `download`).
//!
//! **It outlives the plugin's calls, the tab and the plugin's process.** The download is the
//! core's run, not this component's: closing the tab or the plugin's idle stop leaves it running
//! (the tray's activity ends with the process, and comes back once the plugin runs again and
//! finds the run). What is needed to follow it again is kept in the data file [`FILE`].

use crate::format::bytes_text;
use crate::host::Host;
use crate::pull_log::PullLog;
use crate::registry::Layer;
use crate::runs;
use papote_plugin_sdk::background::{BackgroundActivity, BackgroundBegin};
use serde_json::{Value, json};
use std::collections::VecDeque;

/// The data file that names the download followed.
pub const FILE: &str = "download.json";
/// The most of the log read at a tick.
pub const READ_BYTES: u64 = 64 * 1024;
/// Where a log read far behind starts again: this far before its end.
const CATCH_UP_BYTES: u64 = 16 * 1024;
/// How far back the speed is measured.
const RATE_WINDOW_MS: u64 = 15_000;
/// The least time measured before a speed is said.
const RATE_MIN_MS: u64 = 2_000;

/// How a download ended.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum End {
    Done,
    Cancelled,
    Failed(String),
}

/// The download followed.
pub struct Download {
    pub run: String,
    pub model: String,
    /// An update of a model already on disk.
    pub update: bool,
    /// The blobs the registry listed; empty when it could not be read.
    pub layers: Vec<Layer>,
    pub cancelled: bool,
    cursor: u64,
    log: PullLog,
    samples: VecDeque<(u64, u64)>,
    activity: Option<BackgroundActivity>,
    ended: Option<End>,
}

impl Download {
    pub fn new(run: String, model: String, update: bool, layers: Vec<Layer>) -> Download {
        Download {
            run,
            model,
            update,
            layers,
            cancelled: false,
            cursor: 0,
            log: PullLog::default(),
            samples: VecDeque::new(),
            activity: None,
            ended: None,
        }
    }

    /// What [`FILE`] holds.
    pub fn saved(&self) -> String {
        let layers: Vec<Value> = self
            .layers
            .iter()
            .map(|l| json!({ "digest": l.digest, "size": l.size }))
            .collect();
        json!({ "run": self.run, "model": self.model, "update": self.update, "layers": layers, "cancelled": self.cancelled }).to_string()
    }

    /// The download [`FILE`] names, when it reads as one.
    pub fn restored(text: &str) -> Option<Download> {
        let v: Value = serde_json::from_str(text).ok()?;
        let layers = v["layers"].as_array().map_or(Vec::new(), |list| {
            list.iter()
                .filter_map(|l| {
                    Some(Layer {
                        digest: l["digest"].as_str().filter(|d| d.len() == 71)?.to_owned(),
                        size: l["size"].as_u64()?,
                    })
                })
                .collect()
        });
        let mut d = Download::new(
            v["run"].as_str()?.to_owned(),
            v["model"].as_str()?.to_owned(),
            v["update"].as_bool().unwrap_or(false),
            layers,
        );
        d.cancelled = v["cancelled"].as_bool().unwrap_or(false);
        Some(d)
    }

    /// Bytes done and in all (none when neither the registry nor the output said).
    pub fn amounts(&self) -> (u64, Option<u64>) {
        let part = |percent: u8, size: u64| size.saturating_mul(u64::from(percent.min(100))) / 100;
        if !self.layers.is_empty() {
            let total = self.layers.iter().map(|l| l.size).sum::<u64>();
            if self.log.succeeded() {
                return (total, Some(total));
            }
            let done = self
                .layers
                .iter()
                .filter_map(|l| {
                    self.log
                        .bars
                        .get(l.short())
                        .map(|b| part(b.percent, l.size))
                })
                .sum();
            return (done, Some(total));
        }
        let sizes: Option<Vec<u64>> = self.log.bars.values().map(|b| b.size).collect();
        let total = sizes.filter(|s| !s.is_empty()).map(|s| s.iter().sum());
        let done = self
            .log
            .bars
            .values()
            .filter_map(|b| Some(part(b.percent, b.size?)))
            .sum();
        (done, total)
    }

    /// Bytes a second over the last seconds, once measured long enough.
    pub fn rate(&self) -> Option<u64> {
        let (first, last) = (self.samples.front()?, self.samples.back()?);
        let span = last.0.saturating_sub(first.0);
        (span >= RATE_MIN_MS && last.1 > first.1)
            .then(|| (last.1 - first.1).saturating_mul(1000) / span)
    }

    /// What the views draw: `{ model, update, state, completed, total, rate, remainingMs, status, reason }`.
    pub fn to_json(&self) -> Value {
        let (completed, total) = self.amounts();
        let rate = self.rate();
        let remaining = match (total, rate) {
            (Some(total), Some(rate)) if rate > 0 => {
                Some(total.saturating_sub(completed).saturating_mul(1000) / rate)
            }
            _ => None,
        };
        let (state, reason) = match &self.ended {
            None => ("running", None),
            Some(End::Done) => ("done", None),
            Some(End::Cancelled) => ("cancelled", None),
            Some(End::Failed(why)) => ("failed", Some(why.clone())),
        };
        json!({
            "model": self.model, "update": self.update, "state": state, "completed": completed,
            "total": total, "rate": rate, "remainingMs": remaining, "status": self.log.status, "reason": reason,
        })
    }

    /// One tick: reads the run, tells the tray; how it ended once it did.
    pub fn tick(&mut self, host: &mut dyn Host) -> Option<End> {
        let read = match runs::read(host, &self.run, self.cursor, READ_BYTES) {
            Ok(read) => read,
            // Gone from the core's table (Papote restarted, or someone forgot it): lost.
            Err(why) if why.contains("unknown") || why.contains("not found") => {
                return Some(self.end(End::Failed("Papote lost track of the download: look in the Models list whether it is there.".into())));
            }
            // Read again at the next tick.
            Err(_) => return None,
        };
        self.log.feed(&runs::text_of(&read));
        let record = &read["run"];
        let cursor = read["cursor"].as_u64().unwrap_or(self.cursor);
        let end = record["logBytes"].as_u64().unwrap_or(cursor);
        self.cursor = if end.saturating_sub(cursor) > READ_BYTES {
            end - CATCH_UP_BYTES
        } else {
            cursor
        };
        let now = host.now_ms();
        self.sample(now);
        self.tell_tray();
        if runs::is_live(record) {
            return None;
        }
        runs::forget(host, &self.run);
        let end = if self.cancelled {
            End::Cancelled
        } else if record["state"] == "succeeded" {
            End::Done
        } else {
            let code = record["exitCode"]
                .as_i64()
                .map_or_else(String::new, |c| format!(" (exit code {c})"));
            End::Failed(self.log.error.clone().unwrap_or_else(|| {
                format!("ollama pull ended before the model was downloaded{code}")
            }))
        };
        Some(self.end(end))
    }

    fn end(&mut self, end: End) -> End {
        self.activity = None;
        self.ended = Some(end.clone());
        end
    }

    fn sample(&mut self, now: u64) {
        let (done, _) = self.amounts();
        self.samples.push_back((now, done));
        while self
            .samples
            .front()
            .is_some_and(|(t, _)| now.saturating_sub(*t) > RATE_WINDOW_MS)
        {
            self.samples.pop_front();
        }
    }

    fn tell_tray(&mut self) {
        let (done, total) = self.amounts();
        let remaining = self.to_json()["remainingMs"].as_u64();
        let activity = self.activity.get_or_insert_with(|| {
            BackgroundBegin::new(format!("Downloading {}", self.model))
                .key("download")
                .start()
        });
        if let Some(total) = total.filter(|t| *t > 0) {
            activity.set_progress(done as f64 / total as f64);
            activity.set_detail(Some(&format!(
                "{} of {}",
                bytes_text(done),
                bytes_text(total)
            )));
        }
        activity.set_expected_ms(remaining);
    }
}
