//! The tools' work. `generate` checks every input against its bounds, makes sure ComfyUI runs
//! (starting it when the person allowed that and started it from Papote once: the core asks the
//! person first if the conversation's approval mode says so), queues one prompt per image under
//! ids of its own, then waits at most [`WAIT_S`] seconds. A run that takes longer is answered as
//! still going, with its id for `status`: the model is never left without an answer, and the
//! card in the conversation follows the run by itself.

use crate::jobs::{By, Job, new_job_id, parse_run_ref};
use crate::plugin::ComfyUi;
use crate::tools::{MAX_COUNT, WAIT_S};
use crate::workflow::{BUILTIN_ID, MAX_TEXT_INPUT, check_value};
use crate::{api, comfy, words};
use papote_plugin_sdk::{Args, Outbox, ToolCall, ToolResult};
use serde_json::{Map, Value, json};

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
        let size = |k: &str| values.get(k).and_then(Value::as_u64).or_else(|| wf.input(k).and_then(|i| i.default.as_u64()));
        let up = self.ensure_running()?;
        let now = self.host.now_ms();
        let meta = &call.meta["papote/conversation"];
        let takes_seed = wf.input("seed").is_some();
        let mut images = Vec::new();
        for n in 0..count {
            images.push(self.new_image(takes_seed, seed.map(|s| (s + n as u64) & crate::workflow::MAX_SEED)));
        }
        let job = Job {
            id: new_job_id(self.host.random()),
            created: now,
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
        };
        self.jobs.push(job);
        let j = self.jobs.len() - 1;
        if up {
            for n in 0..count {
                self.submit(j, n);
            }
        }
        self.save_jobs();
        let id = self.jobs[j].id.clone();
        self.wait(&id, out);
        Ok(self.answer(&id, true))
    }

    /// Waits up to [`WAIT_S`] for run `id` to end, moving every run on meanwhile.
    fn wait(&mut self, id: &str, out: &mut Outbox) {
        let start = self.host.now_ms();
        loop {
            let changed = self.pump_once();
            if !changed.is_empty() {
                out.event("jobs", json!({ "jobs": changed }));
            }
            let over = self.job_index(id).is_none_or(|j| self.jobs[j].is_final());
            if over || self.host.now_ms().saturating_sub(start) + POLL_MS > WAIT_S * 1000 {
                return;
            }
            self.host.sleep_ms(POLL_MS);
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
            let Some((id, _)) = parse_run_ref(run) else {
                return Err(format!("{:?} is not a run id: give the id comfyui__generate answered, like r7k2m9qa.", api::cut(run, 40)));
            };
            if self.job_index(&id).is_none() {
                return Err(format!("There is no run {id}: give the id comfyui__generate answered in this conversation."));
            }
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
        let up = match up {
            Ok(version) => {
                let q = self.queue().unwrap_or_default();
                Ok((version, q.running.len(), q.pending.len()))
            }
            Err(e) => Err(e),
        };
        let starting = up.is_err() && comfy::our_run(self.host.as_mut()).is_some_and(|r| comfy::is_live(&r));
        let on = self.workflows.iter().filter(|w| w.enabled).count();
        Ok(ToolResult::text(words::comfy_status(up, starting, on)))
    }

    pub fn cancel_tool(&mut self, call: ToolCall<'_>) -> Result<ToolResult, String> {
        let args = Args::new(call.arguments);
        args.only_for(&["run"], "this tool")?;
        let ids: Vec<String> = match args.opt_string("run")? {
            Some(run) => {
                let Some((id, _)) = parse_run_ref(run) else {
                    return Err(format!("{:?} is not a run id: give the id comfyui__generate answered.", api::cut(run, 40)));
                };
                if self.job_index(&id).is_none() {
                    return Err(format!("There is no run {id}."));
                }
                vec![id]
            }
            None => {
                let mine = call.meta["papote/conversation"]["id"].as_str().map(str::to_owned);
                self.jobs
                    .iter()
                    .filter(|j| !j.is_final() && matches!(&j.by, By::Agent { conversation, .. } if *conversation == mine && mine.is_some()))
                    .map(|j| j.id.clone())
                    .collect()
            }
        };
        let mut stopped = 0;
        for id in &ids {
            stopped += self.cancel_job(id)?;
        }
        Ok(ToolResult::text(match (ids.len(), stopped) {
            (0, _) => "Nothing to stop: no run of this conversation is still going.".to_owned(),
            (_, 0) => "Nothing to stop: those images were already done.".to_owned(),
            (_, 1) => "Stopped 1 image. Anything else ComfyUI is doing goes on.".to_owned(),
            (_, n) => format!("Stopped {n} images. Anything else ComfyUI is doing goes on."),
        }))
    }

    /// Cancels the images of run `id` not yet over, each by its own prompt id: ComfyUI stops
    /// only that prompt, running or waiting. Answers how many it stopped.
    pub fn cancel_job(&mut self, id: &str) -> Result<usize, String> {
        let Some(j) = self.job_index(id) else { return Ok(0) };
        let now = self.host.now_ms();
        let mut stopped = 0;
        for n in 0..self.jobs[j].images.len() {
            let image = self.jobs[j].images[n].clone();
            let cancelled = match image.state {
                crate::jobs::State::Waiting => true,
                crate::jobs::State::Queued | crate::jobs::State::Running => {
                    let url = format!("{}/api/jobs/{}/cancel", api::BASE, image.prompt_id);
                    match self.host.post(&url, &json!({}), crate::plugin::QUICK) {
                        Ok((200, body)) => serde_json::from_slice::<Value>(&body).ok().and_then(|v| v["cancelled"].as_bool()).unwrap_or(false),
                        Ok((code, _)) => return Err(format!("ComfyUI answered HTTP {code} to the cancel; the image may still be made.")),
                        Err(e) => return Err(format!("Could not reach ComfyUI to cancel ({e}); the image may still be made.")),
                    }
                }
                _ => false,
            };
            if cancelled {
                let image = &mut self.jobs[j].images[n];
                image.state = crate::jobs::State::Cancelled;
                image.ended = Some(now);
                image.ahead = None;
                stopped += 1;
            }
        }
        if stopped > 0 {
            self.save_jobs();
        }
        Ok(stopped)
    }
}

#[cfg(test)]
#[path = "generate_tests.rs"]
mod tests;
