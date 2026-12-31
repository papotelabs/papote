//! The plugin: its state (loaded from `/data` on first use, so a restarted component carries on),
//! the pump that moves runs on, and the dispatch of tools (`generate.rs`), the tab's and the
//! cards' handlers (`handlers.rs`) and the workflows screen's (`workflow_handlers.rs`).
//!
//! **The pump.** While a run is not over, a timer (`pump`, each second) asks ComfyUI where its
//! images are: it queues those waiting for ComfyUI to start, reads the queue and the history of
//! the others, saves what changed and tells every open view (`view.event` `jobs`). It stops when
//! every run is over, and is set again by any call that finds one going.

use crate::api::{self, BASE, CLIENT_ID, Queue};
use crate::host::{Host, uuid};
use crate::jobs::{Image, Job, START_WAIT_MS, State};
use crate::store::{self, Config};
use crate::workflow::Workflow;
use papote_plugin_sdk::{Outbox, RpcError, ToolCall, ToolResult};
use serde_json::{Map, Value, json};
use std::collections::HashMap;
use std::time::Duration;

/// The pump's timer and its period.
pub const PUMP: &str = "pump";
const PUMP_MS: u32 = 1000;
/// How long one of ComfyUI's answers may take: it is on this machine.
pub const QUICK: Duration = Duration::from_secs(3);

pub struct ComfyUi {
    pub host: Box<dyn Host>,
    loaded: bool,
    pub config: Config,
    pub workflows: Vec<Workflow>,
    pub jobs: Vec<Job>,
    pumping: bool,
    /// `/api/object_info/<class>` answers, by class: what a workflow's check reads.
    pub object_info: HashMap<String, Value>,
    /// ComfyUI's last stats, for its `--output-directory`.
    pub stats: Option<api::Stats>,
}

impl ComfyUi {
    pub fn new(host: Box<dyn Host>) -> Self {
        ComfyUi {
            host,
            loaded: false,
            config: Config::default(),
            workflows: Vec::new(),
            jobs: Vec::new(),
            pumping: false,
            object_info: HashMap::new(),
            stats: None,
        }
    }

    /// Loads the data files once.
    pub fn load(&mut self) {
        if self.loaded {
            return;
        }
        self.loaded = true;
        self.config = store::load_config(self.host.as_mut());
        self.workflows = store::load_workflows(self.host.as_mut());
        self.jobs = store::load_jobs(self.host.as_mut());
    }

    pub fn save_config(&mut self) -> Result<(), String> {
        store::save_config(self.host.as_mut(), &self.config)
    }

    pub fn save_workflows(&mut self) -> Result<(), String> {
        store::save_workflows(self.host.as_mut(), &self.workflows)
    }

    pub fn save_jobs(&mut self) {
        if let Err(e) = store::save_jobs(self.host.as_mut(), &mut self.jobs) {
            eprintln!("comfyui: {e}");
        }
    }

    pub fn job_index(&self, id: &str) -> Option<usize> {
        self.jobs.iter().position(|j| j.id == id)
    }

    pub fn workflow(&self, id: &str) -> Option<&Workflow> {
        self.workflows.iter().find(|w| w.id == id)
    }

    /// Sets the pump going while a run is not over, and stops it once all are.
    pub fn keep_pumping(&mut self, out: &mut Outbox) {
        let active = self.jobs.iter().any(|j| !j.is_final());
        if active && !self.pumping {
            out.every(PUMP, PUMP_MS);
            self.pumping = true;
        } else if !active && self.pumping {
            out.stop_timer(PUMP);
            self.pumping = false;
        }
    }

    /// Queues image `n` of run `j` in ComfyUI.
    pub fn submit(&mut self, j: usize, n: usize) {
        let now = self.host.now_ms();
        let job = self.jobs[j].clone();
        let Some(wf) = self.workflow(&job.workflow).cloned() else {
            let image = &mut self.jobs[j].images[n];
            image.state = State::Failed;
            image.error = Some(format!("the workflow {} was removed", job.workflow));
            image.ended = Some(now);
            return;
        };
        let mut values: Map<String, Value> = job.values.clone();
        values.insert("prompt".into(), json!(job.prompt));
        if let Some(seed) = job.images[n].seed {
            values.insert("seed".into(), json!(seed));
        }
        let body = json!({ "prompt": wf.apply(&values), "prompt_id": job.images[n].prompt_id, "client_id": CLIENT_ID });
        let answer = self.host.post(&format!("{BASE}/api/prompt"), &body, QUICK);
        let image = &mut self.jobs[j].images[n];
        match answer {
            Ok((200, _)) => {
                image.state = State::Queued;
                image.queued_at = Some(now);
                image.seen = Some(now);
            }
            Ok((400, body)) => {
                image.state = State::Failed;
                image.error = Some(format!("ComfyUI refused the workflow: {}", api::prompt_refusal(&body)));
                image.ended = Some(now);
            }
            Ok((code, _)) => {
                image.state = State::Failed;
                image.error = Some(format!("ComfyUI answered HTTP {code} to the new prompt"));
                image.ended = Some(now);
            }
            Err(why) => {
                // Not queued: it stays waiting, and the start's deadline still runs.
                eprintln!("comfyui: queueing {} failed: {why}", image.prompt_id);
            }
        }
    }

    /// One turn of the pump: answers the summaries of the runs that changed.
    pub fn pump_once(&mut self) -> Vec<Value> {
        self.load();
        let now = self.host.now_ms();
        let mut changed: Vec<usize> = Vec::new();
        let waiting: Vec<(usize, usize)> = self
            .jobs
            .iter()
            .enumerate()
            .flat_map(|(j, job)| job.images.iter().enumerate().filter(|(_, i)| i.state == State::Waiting).map(move |(n, _)| (j, n)))
            .collect();
        if !waiting.is_empty() {
            let up = crate::comfy::stats(self.host.as_mut()).is_ok();
            for (j, n) in waiting {
                if up {
                    self.submit(j, n);
                } else if now.saturating_sub(self.jobs[j].created) > START_WAIT_MS {
                    let image = &mut self.jobs[j].images[n];
                    image.state = State::Failed;
                    image.error = Some("ComfyUI did not answer within 3 minutes of being started".into());
                    image.ended = Some(now);
                }
                if self.jobs[j].images[n].state != State::Waiting {
                    changed.push(j);
                }
            }
        }
        let busy = self.jobs.iter().any(|j| j.images.iter().any(|i| matches!(i.state, State::Queued | State::Running)));
        if busy {
            let queue = self.queue();
            let host = &mut self.host;
            for (j, job) in self.jobs.iter_mut().enumerate() {
                let mut history = |id: &str| -> Option<Result<Option<api::Ended>, String>> {
                    match host.get(&format!("{BASE}/api/history/{id}"), api::MAX_BODY, QUICK) {
                        Ok((200, body)) => Some(api::parse_history(&body, id)),
                        _ => None,
                    }
                };
                if job.advance(queue.as_ref(), now, &mut history) {
                    changed.push(j);
                }
            }
        }
        changed.sort_unstable();
        changed.dedup();
        for &j in &changed {
            self.record_test(j, now);
        }
        if !changed.is_empty() {
            self.save_jobs();
        }
        changed.iter().map(|&j| self.summary(j, now)).collect()
    }

    /// The pump's turn, and the views told.
    pub fn pump(&mut self, out: &mut Outbox) {
        let changed = self.pump_once();
        if !changed.is_empty() {
            out.event("jobs", json!({ "jobs": changed }));
        }
        self.keep_pumping(out);
    }

    /// ComfyUI's queue, or `None` when it does not answer.
    pub fn queue(&mut self) -> Option<Queue> {
        match self.host.get(&format!("{BASE}/api/queue"), api::MAX_BODY, QUICK) {
            Ok((200, body)) => api::parse_queue(&body).ok(),
            _ => None,
        }
    }

    /// A Test run that ended leaves its outcome on its workflow.
    pub fn record_test(&mut self, j: usize, now: u64) {
        let job = &self.jobs[j];
        if !job.test || !job.is_final() {
            return;
        }
        let image = &job.images[0];
        let test = json!({ "at": now, "ok": image.state == State::Done, "seconds": image.seconds(), "message": image.error });
        let id = job.workflow.clone();
        if let Some(wf) = self.workflows.iter_mut().find(|w| w.id == id) {
            wf.last_test = Some(test);
            if let Err(e) = self.save_workflows() {
                eprintln!("comfyui: {e}");
            }
        }
    }

    /// Where ComfyUI saves its images, as far as the plugin knows.
    pub fn output_dir(&self) -> Option<String> {
        crate::comfy::output_dir(self.stats.as_ref(), self.config.comfy_dir.as_deref())
    }

    /// The whole path of a done image, when the output folder is known.
    pub fn path_of(&self, image: &Image) -> Option<String> {
        let out = self.output_dir()?;
        image.file.as_ref().map(|f| crate::comfy::file_path(&out, f))
    }

    /// What a view draws of run `j` at `now`, each image with its path.
    pub fn summary(&self, j: usize, now: u64) -> Value {
        let job = &self.jobs[j];
        let mut s = job.summary(now);
        if let Some(images) = s["images"].as_array_mut() {
            for (n, image) in images.iter_mut().enumerate() {
                image["path"] = json!(self.path_of(&job.images[n]));
            }
        }
        s
    }

    /// A new image of run `j`: a fresh prompt id, and `seed` or a random one when the workflow takes one.
    pub fn new_image(&mut self, takes_seed: bool, seed: Option<u64>) -> Image {
        let id = uuid(self.host.random(), self.host.random());
        let seed = takes_seed.then(|| seed.unwrap_or_else(|| self.host.random() & crate::workflow::MAX_SEED));
        Image::new(id, seed)
    }
}

impl papote_plugin_sdk::Plugin for ComfyUi {
    const NAME: &'static str = "comfyui";
    const VERSION: &'static str = env!("CARGO_PKG_VERSION");

    fn tools(&self) -> Value {
        crate::tools::list()
    }

    fn call_tool(&mut self, call: ToolCall<'_>, out: &mut Outbox) -> Result<ToolResult, String> {
        self.load();
        let result = match call.name {
            "generate" => self.generate(call, out),
            "list_workflows" => self.list_workflows(call),
            "status" => self.status(call, out),
            "cancel" => self.cancel_tool(call),
            other => Err(format!("Unknown tool {other}: this plugin has generate, list_workflows, status and cancel.")),
        };
        self.keep_pumping(out);
        result
    }

    fn handle(&mut self, method: &str, params: &Value, out: &mut Outbox) -> Result<Value, RpcError> {
        self.load();
        let answer = self.handler(method, params, out);
        self.keep_pumping(out);
        answer
    }

    fn timer(&mut self, id: &str, out: &mut Outbox) {
        if id == PUMP {
            self.pump(out);
        }
    }
}

#[cfg(test)]
#[path = "plugin_tests.rs"]
mod tests;
