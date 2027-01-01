//! The tools' work. `generate` checks every input against its bounds, makes sure ComfyUI runs
//! (starting it when the person allowed that and started it from Papote once: the core asks the
//! person first if the conversation's approval mode says so), queues one prompt per image under
//! ids of its own, then waits at most [`WAIT_S`] seconds. A run that takes longer is answered as
//! still going, with its id for `status`: the model is never left without an answer, and the
//! card in the conversation follows the run by itself.

use crate::jobs::{By, Job, Look, State, new_job_id, parse_run_ref};
use crate::plugin::{ComfyUi, ask_in};
use crate::tools::{MAX_COUNT, WAIT_S};
use crate::workflow::{BUILTIN_ID, MAX_TEXT_INPUT, check_value};
use crate::{api, comfy, words};
use papote_plugin_sdk::{Args, Outbox, ToolCall, ToolResult};
use serde_json::{Map, Value, json};

/// What a cancel did: the images it stopped, and those ComfyUI could not say it still holds.
#[derive(Debug, Default, PartialEq)]
pub struct Stopped {
    pub stopped: usize,
    pub unsure: usize,
}

/// How long a cancel may ask ComfyUI, one run's or every run of a conversation: within a
/// handler's 15 s.
pub const CANCEL_BUDGET_MS: u64 = 10_000;

/// How often a waiting tool asks ComfyUI again.
const POLL_MS: u64 = 500;
/// The card kind a run's result shows.
pub const CARD: &str = "image";

impl ComfyUi {
    /// The workflow `id` (the default when absent), if it may run.
    fn pick_workflow(&self, id: Option<&str>) -> Result<crate::workflow::Workflow, String> {
        let id = id.map(str::trim).filter(|s| !s.is_empty()).unwrap_or(BUILTIN_ID);
        match self.workflow(id) {
            Some(wf) if wf.enabled => Ok(wf.clone()),
            Some(_) => Err(format!("The workflow {id} is turned off. Call comfyui__list_workflows for those that are on.")),
            None => {
                Err(format!("There is no workflow {:?}. Call comfyui__list_workflows for the ids, or leave workflow out for the default.", api::cut(id, 40)))
            }
        }
    }

    /// Makes sure ComfyUI runs or starts: answers whether it answers now.
    fn ensure_running(&mut self) -> Result<bool, String> {
        match comfy::stats(self.host.as_mut()) {
            Ok(stats) => {
                // Where it saves its images, for the paths the answer gives.
                if self.config.comfy_dir.is_none()
                    && let Some((dir, start)) = comfy::install(self.host.as_mut(), stats.portable)
                {
                    self.config.comfy_dir = Some(dir);
                    self.config.found = Some(start);
                    if let Err(e) = self.save_config() {
                        eprintln!("comfyui: {e}");
                    }
                }
                self.stats = Some(stats);
                return Ok(true);
            }
            Err(e) => eprintln!("comfyui: ComfyUI does not answer: {e}"),
        }
        if comfy::our_run(self.host.as_mut()).is_some_and(|r| comfy::is_live(&r)) {
            return Ok(false);
        }
        if !self.config.start_for_agents {
            return Err("ComfyUI is not running on this computer, and the person has not allowed agents to start it. Ask the person to start ComfyUI in the ComfyUI tab, then call comfyui__generate again.".into());
        }
        let Some(launch) = self.config.launch.clone() else {
            return Err("ComfyUI is not running, and it was never started from Papote. Ask the person to press Start ComfyUI in the ComfyUI tab once; after that, comfyui__generate can start it by itself.".into());
        };
        comfy::start(self.host.as_mut(), &launch)
            .map_err(|why| format!("ComfyUI is not running and could not be started: {why}. Ask the person to start it in the ComfyUI tab."))?;
        Ok(false)
    }

    pub fn generate(&mut self, call: ToolCall<'_>, out: &mut Outbox) -> Result<ToolResult, String> {
        let args = Args::new(call.arguments);
        args.only_for(&["prompt", "workflow", "width", "height", "seed", "count", "inputs"], "this tool")?;
        let prompt = args.string("prompt")?.trim().to_owned();
        if prompt.is_empty() {
            return Err("prompt is empty: describe the image in words.".into());
        }
        if prompt.chars().count() > MAX_TEXT_INPUT {
            return Err(format!("prompt holds at most {MAX_TEXT_INPUT} characters: describe the image more briefly."));
        }
        let wf = self.pick_workflow(args.opt_string("workflow")?)?;
        let count = args.opt_int("count", 1..=MAX_COUNT)?.unwrap_or(1) as usize;
        let mut values = Map::new();
        if let Some(extra) = args.get("inputs") {
            let Some(extra) = extra.as_object() else { return Err("inputs must be an object of names and values: { \"background\": \"white\" }.".into()) };
            if extra.len() > 20 {
                return Err("inputs holds at most 20 values.".into());
            }
            for (name, value) in extra {
                let Some(input) = wf.input(name).filter(|i| i.name != "prompt") else {
                    let names: Vec<&str> = wf.inputs.iter().filter(|i| i.name != "prompt").map(|i| i.name.as_str()).collect();
                    return Err(format!(
                        "The workflow {} has no input {:?}; it takes {}.",
                        wf.id,
                        api::cut(name, 40),
                        if names.is_empty() { "none but prompt".into() } else { names.join(", ") }
                    ));
                };
                values.insert(input.name.clone(), check_value(input, value)?);
            }
        }
        let mut seed = None;
        for key in ["width", "height", "seed"] {
            let Some(value) = args.get(key) else { continue };
            let Some(input) = wf.input(key) else { return Err(format!("The workflow {} sets its own {key}: leave {key} out.", wf.id)) };
            let checked = check_value(input, value)?;
            if key == "seed" {
                seed = checked.as_u64();
            } else {
                values.insert(key.into(), checked);
            }
        }
        // The seed: `seed`, else `inputs.seed`, else the workflow's own when it keeps one; random
        // only when none is set. Each image's seed is written when it is queued.
        let inputs_seed = values.remove("seed").and_then(|s| s.as_u64());
        let seed = seed.or(inputs_seed).or_else(|| wf.fixed_seed());
        let size = |k: &str| values.get(k).and_then(Value::as_u64).or_else(|| wf.input(k).and_then(|i| i.default.as_u64()));
        let meta = &call.meta["papote/conversation"];
        let takes_seed = wf.input("seed").is_some();
        let mut images = Vec::new();
        for n in 0..count {
            images.push(self.new_image(takes_seed, seed.map(|s| (s + n as u64) & crate::workflow::MAX_SEED)));
        }
        let mut job = Job {
            id: new_job_id(self.host.random()),
            created: 0,
            by: By::Agent { conversation: meta["id"].as_str().map(str::to_owned), title: meta["title"].as_str().map(|t| api::cut(t, 80)) },
            workflow: wf.id.clone(),
            workflow_name: wf.name.clone(),
            prompt,
            width: size("width"),
            height: size("height"),
            steps: wf.steps,
            values,
            images,
            test: false,
            revision: Some(wf.revision()),
        };
        // A run the plugin could not keep is refused before ComfyUI is asked or started.
        crate::store::room_for(&self.jobs, &job)?;
        let up = self.ensure_running()?;
        job.created = self.host.now_ms();
        let id = job.id.clone();
        let j = self.add_job(job)?;
        if up {
            for n in 0..count {
                self.submit(j, n);
            }
        }
        self.save_jobs();
        self.wait(&id, out);
        Ok(self.answer(&id, true))
    }

    /// Waits up to [`WAIT_S`] for run `id` to end, moving every run on meanwhile: no request to
    /// ComfyUI starts after the wait's end, and each gets only the time left.
    fn wait(&mut self, id: &str, out: &mut Outbox) {
        let end = self.host.now_ms() + WAIT_S * 1000;
        loop {
            let changed = self.pump_once(end);
            if !changed.is_empty() {
                out.event("jobs", json!({ "jobs": changed }));
            }
            let over = self.job_index(id).is_none_or(|j| self.jobs[j].is_final());
            if over || self.host.now_ms() + POLL_MS > end {
                return;
            }
            self.host.sleep_ms(POLL_MS);
        }
    }

    /// Run `run` as a model names it, when it is one of conversation `mine`'s: another's runs are
    /// neither read nor stopped, and are answered as no run at all.
    fn own_run(&self, run: &str, mine: Option<&str>) -> Result<String, String> {
        let Some((id, _)) = parse_run_ref(run) else {
            return Err(format!("{:?} is not a run id: give the id comfyui__generate answered, like r7k2m9qa.", api::cut(run, 40)));
        };
        match self.job_index(&id) {
            Some(j) if self.jobs[j].is_of(mine) => Ok(id),
            _ => Err(format!("There is no run {id} in this conversation: give the id comfyui__generate answered here.")),
        }
    }

    /// The answer for run `id` as it stands, with its card when `card`.
    fn answer(&mut self, id: &str, card: bool) -> ToolResult {
        let Some(j) = self.job_index(id) else { return ToolResult::error(format!("The run {id} is no longer kept.")) };
        let now = self.host.now_ms();
        let job = self.jobs[j].clone();
        let (text, failed) = if job.is_final() { words::ended(&job, &|i| self.path_of(i)) } else { (words::going(&job, now), false) };
        let mut result = if failed { ToolResult::error(text.clone()) } else { ToolResult::text(text.clone()) };
        if card {
            let data = json!({ "v": 1, "job": job.id, "prompt": job.prompt, "workflow": job.workflow, "workflowName": job.workflow_name,
                "width": job.width, "height": job.height, "steps": job.steps, "seeds": job.images.iter().map(|i| i.seed).collect::<Vec<_>>(),
                "received": text, "created": job.created });
            let fallback = format!("ComfyUI · {} · \"{}\"", job.workflow_name, api::cut(&job.prompt, 120));
            result = result.with_card(CARD, data, fallback);
        }
        result
    }

    pub fn list_workflows(&mut self, call: ToolCall<'_>) -> Result<ToolResult, String> {
        Args::new(call.arguments).only_for(&[], "this tool")?;
        let on: Vec<String> = self.workflows.iter().filter(|w| w.enabled).map(|w| w.for_model()).collect();
        if on.is_empty() {
            return Ok(ToolResult::text("No workflow is on: the person turned them all off in the ComfyUI tab's Agent workflows. Ask them to turn one on."));
        }
        let default = if self.workflow(BUILTIN_ID).is_some_and(|w| w.enabled) { format!(" Leave workflow out for {BUILTIN_ID}.") } else { String::new() };
        Ok(ToolResult::text(format!("Workflows comfyui__generate can use ({}).{default}\n{}", on.len(), on.join("\n"))))
    }

    pub fn status(&mut self, call: ToolCall<'_>, out: &mut Outbox) -> Result<ToolResult, String> {
        let args = Args::new(call.arguments);
        args.only_for(&["run", "wait"], "this tool")?;
        if let Some(run) = args.opt_string("run")? {
            let id = self.own_run(run, call.meta["papote/conversation"]["id"].as_str())?;
            if args.opt_bool("wait")?.unwrap_or(true) {
                self.wait(&id, out);
            }
            return Ok(self.answer(&id, false));
        }
        let up = comfy::stats(self.host.as_mut()).map(|s| {
            let version = s.version.clone();
            self.stats = Some(s);
            version
        });
        // A queue that did not answer is unknown, not empty.
        let up = up.map(|version| (version, self.queue().map(|q| (q.running.len(), q.pending.len()))));
        let starting = up.is_err() && comfy::our_run(self.host.as_mut()).is_some_and(|r| comfy::is_live(&r));
        let on = self.workflows.iter().filter(|w| w.enabled).count();
        Ok(ToolResult::text(words::comfy_status(up, starting, on)))
    }

    pub fn cancel_tool(&mut self, call: ToolCall<'_>) -> Result<ToolResult, String> {
        let args = Args::new(call.arguments);
        args.only_for(&["run"], "this tool")?;
        let mine = call.meta["papote/conversation"]["id"].as_str();
        let ids: Vec<String> = match args.opt_string("run")? {
            Some(run) => vec![self.own_run(run, mine)?],
            None => self.jobs.iter().filter(|j| !j.is_final() && j.is_of(mine)).map(|j| j.id.clone()).collect(),
        };
        // One time for every run: what is not reached in it is unsure, never stopped.
        let end = self.host.now_ms() + CANCEL_BUDGET_MS;
        let mut done = Stopped::default();
        for id in &ids {
            let one = self.cancel_job(id, end)?;
            done.stopped += one.stopped;
            done.unsure += one.unsure;
        }
        let unsure = match done.unsure {
            0 => String::new(),
            1 => " ComfyUI could not say whether it still holds 1 image: it is not sent again, and the card shows whether it is made.".to_owned(),
            n => format!(" ComfyUI could not say whether it still holds {n} images: they are not sent again, and the card shows whether they are made."),
        };
        Ok(ToolResult::text(match (ids.len(), done.stopped) {
            (0, _) => "Nothing to stop: no run of this conversation is still going.".to_owned(),
            (_, 0) if done.unsure == 0 => "Nothing to stop: those images were already done.".to_owned(),
            (_, 0) => unsure.trim_start().to_owned(),
            (_, 1) => format!("Stopped 1 image. Anything else ComfyUI is doing goes on.{unsure}"),
            (_, n) => format!("Stopped {n} images. Anything else ComfyUI is doing goes on.{unsure}"),
        }))
    }

    /// Cancels the images of run `id` not yet over, each by its own prompt id: ComfyUI stops
    /// only that prompt, running or waiting. No request to ComfyUI starts after `deadline`: an
    /// image not reached by then is marked to stop and counted as unsure, and the pump cancels it
    /// when ComfyUI shows it. Those stopped before a cancel that failed are kept as stopped.
    pub fn cancel_job(&mut self, id: &str, deadline: u64) -> Result<Stopped, String> {
        let Some(j) = self.job_index(id) else { return Ok(Stopped::default()) };
        let outer = self.deadline.replace(self.deadline.map_or(deadline, |d| d.min(deadline)));
        let now = self.host.now_ms();
        let before = self.jobs[j].clone();
        let mut done = Stopped::default();
        let mut failure = None;
        let mut made = Vec::new();
        for n in 0..self.jobs[j].images.len() {
            match self.cancel_image(j, n, now, &mut made) {
                Cancel::Stopped => done.stopped += 1,
                Cancel::Unsure => done.unsure += 1,
                Cancel::Not => {}
                Cancel::Failed(why) => {
                    failure = Some(why);
                    break;
                }
            }
        }
        if self.jobs[j] != before {
            // An image found made keeps its folder, and a Test its outcome, as the pump's would.
            self.stamp_dirs(&made);
            self.record_test(j, now);
            self.save_jobs();
        }
        self.deadline = outer;
        failure.map_or(Ok(done), Err)
    }

    /// Cancels image `n` of run `j` within the deadline in progress; `made` gets it when its
    /// history says it was made meanwhile.
    pub(crate) fn cancel_image(&mut self, j: usize, n: usize, now: u64, made: &mut Vec<(usize, usize)>) -> Cancel {
        let image = self.jobs[j].images[n].clone();
        match image.state {
            State::Waiting => {}
            State::Queued | State::Running => {
                let url = format!("{}/api/jobs/{}/cancel", api::BASE, image.prompt_id);
                match ask_in(self.host.as_mut(), self.deadline, |h, t| h.post(&url, &json!({}), t)) {
                    // Not asked: no time left.
                    None => {
                        self.jobs[j].images[n].stop = true;
                        return Cancel::Unsure;
                    }
                    Some(Ok((200, body))) if serde_json::from_slice::<Value>(&body).ok().and_then(|v| v["cancelled"].as_bool()) == Some(true) => {}
                    // `false`: ComfyUI holds it neither waiting nor running. Another has just
                    // ended, as the pump reads; one sent with no answer may have, or never
                    // reached ComfyUI: its history tells.
                    Some(Ok((200, _))) if image.sent.is_some() => match self.history_of(&image.prompt_id) {
                        Look::Ended(ended) => {
                            self.jobs[j].images[n].take_ended(ended, now);
                            made.push((j, n));
                            return Cancel::Not;
                        }
                        Look::Absent => {}
                        _ => {
                            self.jobs[j].images[n].stop = true;
                            return Cancel::Unsure;
                        }
                    },
                    Some(Ok((200, _))) => return Cancel::Not,
                    Some(Ok((code, _))) => return Cancel::Failed(format!("ComfyUI answered HTTP {code} to the cancel; the image may still be made.")),
                    Some(Err(e)) => return Cancel::Failed(format!("Could not reach ComfyUI to cancel ({e}); the image may still be made.")),
                }
            }
            _ => return Cancel::Not,
        }
        let image = &mut self.jobs[j].images[n];
        image.state = State::Cancelled;
        image.ended = Some(now);
        image.ahead = None;
        image.sent = None;
        Cancel::Stopped
    }

    /// What ComfyUI's history says of prompt `id`, within the deadline in progress.
    fn history_of(&mut self, id: &str) -> Look {
        match ask_in(self.host.as_mut(), self.deadline, |h, t| h.get(&format!("{}/api/history/{id}", api::BASE), api::MAX_BODY, t)) {
            None => Look::Later,
            Some(Ok((200, body))) => match api::parse_history(&body, id) {
                Ok(Some(ended)) => Look::Ended(ended),
                Ok(None) => Look::Absent,
                Err(_) => Look::Unread,
            },
            Some(_) => Look::Unread,
        }
    }
}

/// How one image's cancel went.
pub(crate) enum Cancel {
    Stopped,
    /// Not known to be stopped: not reached in time, or its history did not answer. Marked to stop.
    Unsure,
    /// Over already, or ending: nothing to stop.
    Not,
    Failed(String),
}

#[cfg(test)]
#[path = "generate_tests.rs"]
mod tests;
