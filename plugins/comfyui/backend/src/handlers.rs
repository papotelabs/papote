//! The views' handlers: the tab's state and its Start, Stop and folder; a card's run, Cancel and
//! Make a variation; an image's preview. What changes the person's setup (the folder, starting or
//! stopping ComfyUI, whether agents may start it) answers only a call the host marks as the
//! person's (`_meta["papote/actsForPerson"]`, set for the tab alone): a card or another view
//! cannot make it.

use crate::api;
use crate::jobs::{State, parse_run_ref};
use crate::plugin::{ComfyUi, QUICK};
use crate::store::Launch;
use crate::{comfy, host};
use papote_plugin_sdk::{Args, Outbox, RpcError};
use serde_json::{Value, json};

/// The largest preview a view is sent (the image component's own limit).
const MAX_PREVIEW: usize = 2_500_000;
/// The most images one run holds, variations included.
const MAX_IMAGES: usize = 8;

/// Whether the host marked this call as the person's own.
pub fn by_person(params: &Value) -> bool {
    params["_meta"]["papote/actsForPerson"] == true
}

fn person_only(params: &Value) -> Result<(), RpcError> {
    if by_person(params) { Ok(()) } else { Err(RpcError::failed("Only the person can do this, from the ComfyUI tab.")) }
}

fn bad(e: String) -> RpcError {
    RpcError::invalid_params(e)
}

/// The image's type from its first bytes.
fn mime_of(bytes: &[u8]) -> Option<&'static str> {
    if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        Some("image/png")
    } else if bytes.len() > 12 && &bytes[..4] == b"RIFF" && &bytes[8..12] == b"WEBP" {
        Some("image/webp")
    } else if bytes.starts_with(&[0xFF, 0xD8, 0xFF]) {
        Some("image/jpeg")
    } else {
        None
    }
}

impl ComfyUi {
    pub fn handler(&mut self, method: &str, params: &Value, out: &mut Outbox) -> Result<Value, RpcError> {
        match method {
            "state.read" => Ok(self.state_read()),
            "comfy.start" => self.comfy_start(params),
            "comfy.stop" => self.comfy_stop(params),
            "config.set" => self.config_set(params),
            "job.get" => self.job_get(params),
            "job.cancel" => self.job_cancel(params, out),
            "job.variation" => self.job_variation(params, out),
            "image.source" => self.image_source(params),
            m if m.starts_with("workflows.") => self.workflow_handler(m, params, out),
            other => Err(RpcError::new(-32601, format!("unknown method {other}"))),
        }
    }

    /// Everything the tab draws, read fresh: ComfyUI, its run, the folder, the queue, the run going.
    fn state_read(&mut self) -> Value {
        let stats = comfy::stats(self.host.as_mut());
        let run = comfy::our_run(self.host.as_mut());
        let mut run_view = Value::Null;
        if let Some(r) = &run {
            let live = comfy::is_live(r);
            let lines = if live { Vec::new() } else { comfy::last_lines(self.host.as_mut(), r, 6) };
            run_view = json!({ "id": r["id"], "state": r["state"], "exitCode": r["exitCode"], "live": live, "lastLines": lines });
        }
        let mut comfy_view = json!({ "up": false, "address": api::ADDRESS });
        let mut queue = Value::Null;
        match stats {
            Ok(s) => {
                let mut changed = false;
                if let Some((comfy_dir, start)) = comfy::install(self.host.as_mut(), s.portable) {
                    changed |= self.config.comfy_dir.as_deref() != Some(&comfy_dir) || self.config.found.as_deref() != Some(&start);
                    self.config.comfy_dir = Some(comfy_dir);
                    self.config.found = Some(start);
                }
                if s.version.is_some() && s.version != self.config.version {
                    self.config.version = s.version.clone();
                    changed = true;
                }
                if changed {
                    // Another installation answers: its nodes and models are not the last one's.
                    self.object_info.clear();
                    if let Err(e) = self.save_config() {
                        eprintln!("comfyui: {e}");
                    }
                }
                comfy_view = json!({ "up": true, "address": api::ADDRESS, "version": s.version, "vramTotal": s.vram_total, "vramFree": s.vram_free });
                self.stats = Some(s);
                if let Some(q) = self.queue() {
                    queue = json!({ "running": q.running.len(), "pending": q.pending.len() });
                }
            }
            Err(e) => comfy_view["why"] = json!(api::cut(&e, 200)),
        }
        let now = self.host.now_ms();
        let current = self.jobs.iter().rposition(|j| !j.is_final() && !j.test).map(|j| self.summary(j, now));
        let folder = self.config.folder.clone().or_else(|| self.config.found.clone());
        let command = folder.as_deref().and_then(|f| {
            let first = self.config.launch.clone().or_else(|| comfy::launches(f).into_iter().next())?;
            Some(comfy::shown(&first, f))
        });
        json!({
            "comfy": comfy_view, "run": run_view, "queue": queue, "current": current,
            "folder": self.config.folder, "found": self.config.found, "command": command,
            "startForAgents": self.config.start_for_agents, "startedOnce": self.config.launch.is_some(),
            "version": self.config.version,
            "workflows": { "on": self.workflows.iter().filter(|w| w.enabled).count(), "total": self.workflows.len() },
        })
    }

    /// Starts ComfyUI from `folder` (the one chosen, else the one found), trying each command it
    /// may be started with until one is there.
    fn comfy_start(&mut self, params: &Value) -> Result<Value, RpcError> {
        person_only(params)?;
        let args = Args::new(params);
        args.only(&["folder"]).map_err(bad)?;
        if comfy::stats(self.host.as_mut()).is_ok() {
            return Err(RpcError::failed(format!("ComfyUI already answers on {}.", api::ADDRESS)));
        }
        if let Some(r) = comfy::our_run(self.host.as_mut()) {
            if comfy::is_live(&r) {
                return Ok(json!({ "started": true, "run": r["id"] }));
            }
            comfy::forget(self.host.as_mut(), &r);
        }
        let folder = args.opt_string("folder").map_err(bad)?.map(str::to_owned).or_else(|| self.config.folder.clone()).or_else(|| self.config.found.clone());
        let Some(folder) = folder else { return Err(RpcError::failed("Choose ComfyUI's folder first: Change folder.")) };
        comfy::check_folder(&folder).map_err(bad)?;
        let folder = folder.trim().to_owned();
        let mut last = String::new();
        // The command that ran from this folder first, then the others it may be started with:
        // the one saved may be gone (a .venv removed) while another is there.
        let mut candidates: Vec<Launch> = comfy::launches(&folder);
        if let Some(l) = self.config.launch.clone().filter(|_| self.config.folder.as_deref() == Some(folder.as_str())) {
            candidates.retain(|c| *c != l);
            candidates.insert(0, l);
        }
        // Another ComfyUI may answer after this: what the last one said of its nodes goes.
        self.object_info.clear();
        for launch in candidates {
            match comfy::start(self.host.as_mut(), &launch) {
                Ok(run) => {
                    self.config.folder = Some(folder);
                    self.config.launch = Some(launch);
                    self.save_config().map_err(RpcError::failed)?;
                    return Ok(json!({ "started": true, "run": run["id"] }));
                }
                Err(why) if comfy::is_missing(&why) => last = why,
                Err(why) => return Err(RpcError::failed(format!("ComfyUI could not be started: {why}"))),
            }
        }
        eprintln!("comfyui: no command found under the folder: {last}");
        Err(RpcError::failed(format!(
            "No ComfyUI to start in {}: it holds neither python_embeded (the portable build) nor a .venv or venv. Choose the folder ComfyUI is in.",
            api::cut(&folder, 200)
        )))
    }

    /// Stops the ComfyUI Papote started; never one started elsewhere.
    fn comfy_stop(&mut self, params: &Value) -> Result<Value, RpcError> {
        person_only(params)?;
        Args::new(params).only(&[]).map_err(bad)?;
        match comfy::our_run(self.host.as_mut()) {
            Some(r) if comfy::is_live(&r) => {
                let id = r["id"].as_str().unwrap_or_default().to_owned();
                comfy::stop(self.host.as_mut(), &id).map_err(RpcError::failed)?;
                self.object_info.clear();
                Ok(json!({ "stopped": true }))
            }
            _ => Err(RpcError::failed("This ComfyUI was not started from Papote: stop it where it was started.")),
        }
    }

    fn config_set(&mut self, params: &Value) -> Result<Value, RpcError> {
        person_only(params)?;
        let args = Args::new(params);
        args.only(&["folder", "startForAgents"]).map_err(bad)?;
        if let Some(folder) = args.opt_string("folder").map_err(bad)? {
            comfy::check_folder(folder).map_err(bad)?;
            let folder = folder.trim().to_owned();
            if self.config.folder.as_deref() != Some(folder.as_str()) {
                self.config.folder = Some(folder);
                self.config.launch = None;
            }
        }
        if let Some(on) = args.opt_bool("startForAgents").map_err(bad)? {
            self.config.start_for_agents = on;
        }
        self.save_config().map_err(RpcError::failed)?;
        Ok(json!({ "folder": self.config.folder, "startForAgents": self.config.start_for_agents }))
    }

    /// The run a card or the tab names, as `{ job }`.
    fn job_of(&self, params: &Value) -> Result<usize, RpcError> {
        let args = Args::new(params);
        args.only(&["job"]).map_err(bad)?;
        let id = args.string("job").map_err(bad)?;
        let (id, _) = parse_run_ref(id).ok_or_else(|| bad("job is not a run id".into()))?;
        self.job_index(&id).ok_or_else(|| RpcError::failed("This run is no longer kept: the plugin keeps the last 100."))
    }

    fn job_get(&mut self, params: &Value) -> Result<Value, RpcError> {
        let j = self.job_of(params)?;
        let now = self.host.now_ms();
        Ok(self.summary(j, now))
    }

    /// Stops the images of this run only, each by its own prompt id.
    fn job_cancel(&mut self, params: &Value, out: &mut Outbox) -> Result<Value, RpcError> {
        let j = self.job_of(params)?;
        let id = self.jobs[j].id.clone();
        let deadline = self.host.now_ms() + crate::generate::CANCEL_BUDGET_MS;
        let done = self.cancel_job(&id, deadline).map_err(RpcError::failed)?;
        let now = self.host.now_ms();
        let summary = self.summary(j, now);
        out.event("jobs", json!({ "jobs": [summary.clone()] }));
        Ok(json!({ "stopped": done.stopped, "unsure": done.unsure, "job": summary }))
    }

    /// One more image of the run with a new seed, beside the others; every view is told, as
    /// ComfyUI may refuse it at once and no pump would tell then.
    fn job_variation(&mut self, params: &Value, out: &mut Outbox) -> Result<Value, RpcError> {
        let j = self.job_of(params)?;
        let job = &self.jobs[j];
        let Some(wf) = self.workflow(&job.workflow) else { return Err(RpcError::failed("The workflow of this run was removed.")) };
        if !wf.enabled {
            return Err(RpcError::failed(format!("The workflow {} is turned off in Agent workflows.", wf.name)));
        }
        // The run's settings are the workflow's as it was: changed since, another image would not match them.
        if job.revision.as_ref().is_some_and(|r| *r != wf.revision()) {
            return Err(RpcError::failed(format!("The workflow {} changed since this run: make a new image instead.", wf.name)));
        }
        if wf.input("seed").is_none() {
            return Err(RpcError::failed("This workflow takes no seed: another image would be the same one."));
        }
        if job.images.len() >= MAX_IMAGES {
            return Err(RpcError::failed(format!("A run holds at most {MAX_IMAGES} images.")));
        }
        let image = self.new_image(true, None);
        // An image the plugin could not keep with the others going is refused before ComfyUI is asked.
        crate::store::admit_image(&self.jobs, j, &image).map_err(RpcError::failed)?;
        if comfy::stats(self.host.as_mut()).is_err() {
            return Err(RpcError::failed("ComfyUI is not running: start it in the ComfyUI tab."));
        }
        self.jobs[j].images.push(image);
        let n = self.jobs[j].images.len() - 1;
        self.submit(j, n);
        self.save_jobs();
        let now = self.host.now_ms();
        let summary = self.summary(j, now);
        out.event("jobs", json!({ "jobs": [summary.clone()] }));
        Ok(summary)
    }

    /// An image's preview as `{ mime, data }` (base64), as `ui-image` asks for it: `{ id: "<run>-<n>" }`.
    fn image_source(&mut self, params: &Value) -> Result<Value, RpcError> {
        let args = Args::new(params);
        args.only(&["id"]).map_err(bad)?;
        let id = args.string("id").map_err(bad)?;
        let Some((run, Some(n))) = parse_run_ref(id) else { return Err(bad("id is an image id: <run>-<n>".into())) };
        let j = self.job_index(&run).ok_or_else(|| RpcError::failed("This image is no longer kept."))?;
        let image = self.jobs[j].images.get(n).ok_or_else(|| RpcError::failed("This run has no such image."))?;
        let Some(file) = image.file.clone().filter(|_| image.state == State::Done) else { return Err(RpcError::failed("This image is not made yet.")) };
        // ComfyUI sends a file by its name in its own output folder: one that saves elsewhere now
        // (another installation, another --output-directory) may hold another file of that name.
        if let Some(made_in) = image.dir.clone()
            && let Some(now_in) = self.current_output_dir()
            && !same_dir(&made_in, &now_in)
        {
            return Err(RpcError::failed(format!("This image was saved in {}, and the ComfyUI running now saves elsewhere.", api::cut(&made_in, 200))));
        }
        let (code, body) =
            self.host.get(&api::view_url(&file, true), MAX_PREVIEW, QUICK).map_err(|e| RpcError::failed(format!("ComfyUI did not send the image: {e}")))?;
        if code != 200 {
            return Err(RpcError::failed(format!("ComfyUI answered HTTP {code}: the image may have been moved or deleted.")));
        }
        let mime = mime_of(&body).ok_or_else(|| RpcError::failed("ComfyUI sent something that is not an image."))?;
        Ok(json!({ "mime": mime, "data": host::base64(&body) }))
    }

    /// Where the ComfyUI answering now saves its images, asked now; `None` when it cannot tell.
    fn current_output_dir(&mut self) -> Option<String> {
        let stats = comfy::stats(self.host.as_mut()).ok()?;
        let comfy_dir = if stats.output_dir.is_some() { None } else { comfy::install(self.host.as_mut(), stats.portable).map(|(dir, _)| dir) };
        let dir = comfy::output_dir(Some(&stats), comfy_dir.as_deref());
        self.stats = Some(stats);
        dir
    }
}

/// The same folder, whatever the case of its letters (Windows) or a trailing separator.
fn same_dir(a: &str, b: &str) -> bool {
    let trim = |s: &str| s.trim_end_matches(['\\', '/']).replace('\\', "/").to_lowercase();
    trim(a) == trim(b)
}

#[cfg(test)]
#[path = "handlers_tests.rs"]
mod tests;
