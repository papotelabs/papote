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
use crate::jobs::{Image, Job, Look, START_WAIT_MS, State, UNSURE};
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
    /// When [`Self::object_info`] was first filled: it is asked again after [`INFO_MS`].
    pub info_at: u64,
    /// ComfyUI's last stats, for its `--output-directory`.
    pub stats: Option<api::Stats>,
    /// When the call in progress must be done asking ComfyUI (a tool's wait, a pump): each
    /// request gets the time left, and none starts after it.
    pub(crate) deadline: Option<u64>,
}

/// How long a pump may ask ComfyUI, the timer's or a tool's wait: within a handler's 15 s.
pub const PUMP_BUDGET_MS: u64 = 10_000;
/// How long what ComfyUI said of its nodes and models is kept: another installation may answer later.
pub const INFO_MS: u64 = 60_000;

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
            info_at: 0,
            stats: None,
            deadline: None,
        }
    }

    /// Loads the data files once. An image ComfyUI had is given a fresh while to be seen again:
    /// when it was last seen was not saved each time, and the plugin did not look meanwhile.
    pub fn load(&mut self) {
        if self.loaded {
            return;
        }
        self.loaded = true;
        self.config = store::load_config(self.host.as_mut());
        self.workflows = store::load_workflows(self.host.as_mut());
        self.jobs = store::load_jobs(self.host.as_mut());
        let now = self.host.now_ms();
        for image in self.jobs.iter_mut().flat_map(|j| j.images.iter_mut()) {
            if matches!(image.state, State::Queued | State::Running) {
                image.seen = Some(now);
            }
        }
    }

    /// `want`, or less when the deadline in progress comes first; `None` once it passed.
    pub fn within(&mut self, want: Duration) -> Option<Duration> {
        let Some(deadline) = self.deadline else { return Some(want) };
        let left = deadline.saturating_sub(self.host.now_ms());
        (left > 0).then(|| want.min(Duration::from_millis(left)))
    }

    /// Adds run `job` after making room for it ([`store::admit`]): answers its place, which holds
    /// until the next run is added. Called before any of its images reaches ComfyUI.
    pub fn add_job(&mut self, job: Job) -> Result<usize, String> {
        store::admit(&mut self.jobs, &job)?;
        self.jobs.push(job);
        Ok(self.jobs.len() - 1)
    }

    pub fn save_config(&mut self) -> Result<(), String> {
        store::save_config(self.host.as_mut(), &self.config)
    }

    pub fn save_workflows(&mut self) -> Result<(), String> {
        store::save_workflows(self.host.as_mut(), &self.workflows)
    }

    pub fn save_jobs(&mut self) {
        if let Err(e) = store::save_jobs(self.host.as_mut(), &self.jobs) {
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
        // The prompt id is the plugin's: ComfyUI queues it under that id (0.50's `post_prompt`
        // takes a client's `prompt_id`), so its queue and history tell whether it holds it.
        let body = json!({ "prompt": wf.apply(&values), "prompt_id": job.images[n].prompt_id, "client_id": CLIENT_ID });
        let Some(total) = self.within(QUICK) else { return };
        let answer = self.host.post(&format!("{BASE}/api/prompt"), &body, total);
        let image = &mut self.jobs[j].images[n];
        match answer {
            Ok((200, _)) => {
                image.state = State::Queued;
                image.queued_at = Some(now);
                image.seen = Some(now);
                image.sent = None;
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
                // No answer: ComfyUI may have queued it all the same. It is followed as queued,
                // so a cancel asks ComfyUI, and it is sent again only once ComfyUI shows it does
                // not hold it (`Job::advance`), until 3 minutes after the first try.
                eprintln!("comfyui: queueing {} got no answer: {why}", image.prompt_id);
                image.state = State::Queued;
                image.queued_at = Some(now);
                image.seen = Some(now);
                image.sent = image.sent.or(Some(now));
            }
        }
    }

    /// One turn of the pump, asking ComfyUI until `deadline` at most: answers the summaries of
    /// the runs that changed.
    pub fn pump_once(&mut self, deadline: u64) -> Vec<Value> {
        self.load();
        let outer = self.deadline.replace(self.deadline.map_or(deadline, |d| d.min(deadline)));
        let changed = self.pump_turn();
        self.deadline = outer;
        changed
    }

    fn pump_turn(&mut self) -> Vec<Value> {
        let now = self.host.now_ms();
        let mut changed: Vec<usize> = Vec::new();
        let waiting: Vec<(usize, usize)> = self
            .jobs
            .iter()
            .enumerate()
            .flat_map(|(j, job)| job.images.iter().enumerate().filter(|(_, i)| i.state == State::Waiting).map(move |(n, _)| (j, n)))
            .collect();
        // Whether ComfyUI answers, when asked: one not asked is neither up nor down.
        let up = if waiting.is_empty() { None } else { ask_in(self.host.as_mut(), self.deadline, crate::comfy::stats_in) };
        if let Some(up) = up {
            let up = up.map(|stats| self.stats = Some(stats)).is_ok();
            for (j, n) in waiting {
                // A prompt never sent waits for ComfyUI to start; one sent with no answer, for
                // ComfyUI to take it: each 3 minutes at most.
                let image = &self.jobs[j].images[n];
                let since = image.sent.or((!up).then_some(self.jobs[j].created));
                if since.is_some_and(|at| now.saturating_sub(at) > START_WAIT_MS) {
                    let why = if image.sent.is_some() { UNSURE } else { "ComfyUI did not answer within 3 minutes of being started" };
                    let image = &mut self.jobs[j].images[n];
                    image.state = State::Failed;
                    image.error = Some(why.into());
                    image.ended = Some(now);
                } else if up {
                    self.submit(j, n);
                }
                if self.jobs[j].images[n].state != State::Waiting {
                    changed.push(j);
                }
            }
        }
        let busy = self.jobs.iter().any(|j| j.images.iter().any(|i| matches!(i.state, State::Queued | State::Running)));
        // The images made in this turn: only they are given the folder ComfyUI says now.
        let mut made: Vec<(usize, usize)> = Vec::new();
        // A queue not asked (the turn's time is out) says nothing: the runs are looked at next turn.
        if busy && let Some(queue) = self.queue_look() {
            // A cancel that did not reach ComfyUI in its time is carried out first, once ComfyUI
            // shows the image: before its history reads, so they cannot use the time it needs.
            if let Some(q) = &queue {
                self.carry_out_cancels(q, now, &mut made, &mut changed);
            }
            // An image just cancelled is over: `advance` leaves it, whatever the queue read before said.
            let deadline = self.deadline;
            let host = &mut self.host;
            for (j, job) in self.jobs.iter_mut().enumerate() {
                let was: Vec<State> = job.images.iter().map(|i| i.state).collect();
                let mut history = |id: &str| match ask_in(host.as_mut(), deadline, |h, t| h.get(&format!("{BASE}/api/history/{id}"), api::MAX_BODY, t)) {
                    None => Look::Later,
                    Some(Ok((200, body))) => match api::parse_history(&body, id) {
                        Ok(Some(ended)) => Look::Ended(ended),
                        Ok(None) => Look::Absent,
                        Err(_) => Look::Unread,
                    },
                    Some(_) => Look::Unread,
                };
                if job.advance(queue.as_ref(), now, &mut history) {
                    changed.push(j);
                }
                made.extend(job.images.iter().enumerate().filter(|(n, i)| i.state == State::Done && was[*n] != State::Done).map(|(n, _)| (j, n)));
            }
        }
        changed.sort_unstable();
        changed.dedup();
        self.stamp_dirs(&made);
        for &j in &changed {
            self.record_test(j, now);
        }
        if !changed.is_empty() {
            self.save_jobs();
        }
        changed.iter().map(|&j| self.summary(j, now)).collect()
    }

    /// Sends the cancels still owed (images marked to stop that queue `q` shows), within half the
    /// turn's time left: cancels that hang cannot starve the history reads, which keep the other
    /// half, and a cancel not sent in it is sent next turn. An image a cancel finds made goes in
    /// `made` (the history loop after, seeing it done already, does not add it again).
    fn carry_out_cancels(&mut self, q: &Queue, now: u64, made: &mut Vec<(usize, usize)>, changed: &mut Vec<usize>) {
        let shown = |id: &String| q.running.contains(id) || q.pending.contains(id);
        let stopping: Vec<(usize, usize)> = self
            .jobs
            .iter()
            .enumerate()
            .flat_map(|(j, job)| job.images.iter().enumerate().filter(|(_, i)| i.stop && !i.state.is_final() && shown(&i.prompt_id)).map(move |(n, _)| (j, n)))
            .collect();
        if stopping.is_empty() {
            return;
        }
        let at = self.host.now_ms();
        let half = self.deadline.map(|d| at + d.saturating_sub(at) / 2);
        let outer = std::mem::replace(&mut self.deadline, half);
        for (j, n) in stopping {
            let before = self.jobs[j].images[n].clone();
            self.cancel_image(j, n, now, made);
            if self.jobs[j].images[n] != before {
                changed.push(j);
            }
        }
        self.deadline = outer;
    }

    /// The pump's turn, and the views told.
    pub fn pump(&mut self, out: &mut Outbox) {
        let deadline = self.host.now_ms() + PUMP_BUDGET_MS;
        let changed = self.pump_once(deadline);
        if !changed.is_empty() {
            out.event("jobs", json!({ "jobs": changed }));
        }
        self.keep_pumping(out);
    }

    /// ComfyUI's queue, or `None` when it does not answer.
    pub fn queue(&mut self) -> Option<Queue> {
        self.queue_look().flatten()
    }

    /// ComfyUI's queue: `None` when not asked (no time left), `Some(None)` when it did not answer.
    fn queue_look(&mut self) -> Option<Option<Queue>> {
        let answer = ask_in(self.host.as_mut(), self.deadline, |h, t| h.get(&format!("{BASE}/api/queue"), api::MAX_BODY, t))?;
        Some(match answer {
            Ok((200, body)) => api::parse_queue(&body).ok(),
            _ => None,
        })
    }

    /// Keeps on each image `made` names (run, image), made just now, the output folder ComfyUI
    /// says now, read now: never a guess, nor a folder read before. One left without (the time
    /// was out) reads as the folder ComfyUI says when it is shown; an image made earlier is never
    /// given a folder read later, which another ComfyUI may have.
    pub fn stamp_dirs(&mut self, made: &[(usize, usize)]) {
        if made.is_empty() {
            return;
        }
        let Some(Ok(stats)) = ask_in(self.host.as_mut(), self.deadline, crate::comfy::stats_in) else { return };
        self.stats = Some(stats);
        let dir = self.output_dir();
        for &(j, n) in made {
            let image = &mut self.jobs[j].images[n];
            if image.state == State::Done && image.dir.is_none() {
                image.dir.clone_from(&dir);
            }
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

    /// The whole path of a done image, when the output folder is known: the one it was saved in,
    /// else the one ComfyUI uses now.
    pub fn path_of(&self, image: &Image) -> Option<String> {
        let out = image.dir.clone().or_else(|| self.output_dir())?;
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

/// Asks ComfyUI with the time `deadline` leaves, [`QUICK`] at most. `None` when it is not asked:
/// no time is left, or the time left cut the request short and it failed. A pump or a wait then
/// learns nothing from it, rather than take it for ComfyUI not answering.
pub fn ask_in<T>(host: &mut dyn Host, deadline: Option<u64>, ask: impl FnOnce(&mut dyn Host, Duration) -> Result<T, String>) -> Option<Result<T, String>> {
    let left = deadline.map_or(QUICK, |d| Duration::from_millis(d.saturating_sub(host.now_ms())));
    if left.is_zero() {
        return None;
    }
    let total = left.min(QUICK);
    let answer = ask(host, total);
    (answer.is_ok() || total == QUICK).then_some(answer)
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
