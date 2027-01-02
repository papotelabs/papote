//! A stand-in for the world in the tests: a ComfyUI that answers from what a test sets (its
//! stats, queue, history, nodes and images), the core's runs, a clock that moves only when the
//! plugin sleeps, and data files in memory. Shared through `Rc` so a test reads what the plugin did.

use crate::host::Host;
use crate::plugin::ComfyUi;
use serde_json::{Value, json};
use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;
use std::time::Duration;

#[derive(Default)]
pub struct World {
    pub up: bool,
    pub stats: Value,
    pub folder_paths: Value,
    pub running: Vec<String>,
    pub pending: Vec<String>,
    pub history: HashMap<String, Value>,
    pub object_info: HashMap<String, Value>,
    /// What `/api/prompt` answers; 200 `{}` when `None`.
    pub prompt_answer: Option<(u16, Value)>,
    /// Each prompt queued finishes with an image at the next sleep.
    pub finish_on_sleep: bool,
    /// What `/api/view` answers.
    pub view: Option<(u16, Vec<u8>)>,
    pub posts: Vec<(String, Value)>,
    pub gets: Vec<String>,
    /// The core's run table, and the requests sent to it.
    pub runs: Vec<Value>,
    pub run_calls: Vec<(String, Value)>,
    /// Refusals `run.start` gives, first first; it starts the run once none is left.
    pub start_refusals: Vec<String>,
    pub files: HashMap<String, String>,
    pub now: u64,
    pub random: u64,
    /// `/api/prompt` gives no answer: `Some(true)` after queueing the prompt (the reply was lost),
    /// `Some(false)` without.
    pub prompt_fails: Option<bool>,
    /// A prompt queued is in neither the queue nor the history (it is there, unseen).
    pub hide_queued: bool,
    /// How long each `/api/history/{id}` takes; past the request's own time, it fails then.
    pub history_ms: u64,
    /// `/api/queue` answers HTTP 500.
    pub queue_error: bool,
    /// A cancel gets no answer.
    pub cancel_error: bool,
    /// How long each cancel takes; past the request's own time, it fails then (and with
    /// `cancel_error`, once it took it).
    pub cancel_ms: u64,
    /// Writing a data file fails.
    pub fail_writes: bool,
}

impl World {
    /// The history entry of a prompt that saved `file`.
    pub fn done(&mut self, id: &str, file: &str) {
        self.running.retain(|p| p != id);
        self.pending.retain(|p| p != id);
        let entry = json!({ "status": { "status_str": "success", "messages": [
            ["execution_start", { "timestamp": 1_000 }], ["execution_success", { "timestamp": 3_500 }] ] },
            "outputs": { "9": { "images": [{ "filename": file, "subfolder": "", "type": "output" }] } } });
        self.history.insert(id.to_owned(), entry);
    }

    /// Every prompt id queued so far, in order.
    pub fn queued(&self) -> Vec<String> {
        self.posts.iter().filter(|(u, _)| u.ends_with("/api/prompt")).filter_map(|(_, b)| b["prompt_id"].as_str().map(str::to_owned)).collect()
    }
}

#[derive(Clone)]
pub struct Fake(pub Rc<RefCell<World>>);

impl Fake {
    /// A ComfyUI that runs, version 0.50.0, portable, in `C:\Comfy`.
    pub fn up() -> Fake {
        let fake = Fake::down();
        {
            let mut w = fake.0.borrow_mut();
            w.up = true;
            w.stats = json!({ "system": { "comfyui_version": "0.50.0", "embedded_python": true, "argv": ["main.py"] },
                "devices": [{ "vram_total": 16_000_000_000u64, "vram_free": 12_000_000_000u64 }] });
            w.folder_paths = json!({ "checkpoints": ["C:\\Comfy\\ComfyUI\\models\\checkpoints"] });
        }
        fake
    }

    pub fn down() -> Fake {
        Fake(Rc::new(RefCell::new(World { now: 1_700_000_000_000, random: 0x9e37_79b9_7f4a_7c15, ..World::default() })))
    }

    pub fn plugin(&self) -> ComfyUi {
        let mut p = ComfyUi::new(Box::new(self.clone()));
        p.load();
        p
    }

    pub fn w(&self) -> std::cell::RefMut<'_, World> {
        self.0.borrow_mut()
    }
}

fn queue_entry(n: usize, id: &str) -> Value {
    json!([n, id, {}, {}, []])
}

impl Host for Fake {
    fn get(&mut self, url: &str, _max: usize, total: Duration) -> Result<(u16, Vec<u8>), String> {
        let mut w = self.0.borrow_mut();
        w.gets.push(url.to_owned());
        if !w.up {
            return Err("connection refused".into());
        }
        let path = url.strip_prefix(crate::api::BASE).ok_or("not the granted origin")?;
        if path.starts_with("/api/history/") && w.history_ms > 0 {
            let took = w.history_ms.min(total.as_millis() as u64);
            w.now += took;
            if took < w.history_ms {
                return Err("timed out".into());
            }
        }
        let body = if path == "/api/system_stats" {
            w.stats.clone()
        } else if path == "/internal/folder_paths" {
            w.folder_paths.clone()
        } else if path == "/api/queue" && w.queue_error {
            return Ok((500, Vec::new()));
        } else if path == "/api/queue" {
            let running: Vec<Value> = w.running.iter().enumerate().map(|(n, id)| queue_entry(n, id)).collect();
            let pending: Vec<Value> = w.pending.iter().enumerate().map(|(n, id)| queue_entry(n + 10, id)).collect();
            json!({ "queue_running": running, "queue_pending": pending })
        } else if let Some(id) = path.strip_prefix("/api/history/") {
            w.history.get(id).map(|h| json!({ id: h })).unwrap_or_else(|| json!({}))
        } else if let Some(class) = path.strip_prefix("/api/object_info/") {
            w.object_info.get(class).cloned().unwrap_or_else(|| json!({}))
        } else if path.starts_with("/api/view?") {
            return Ok(w.view.clone().unwrap_or((404, Vec::new())));
        } else {
            return Ok((404, Vec::new()));
        };
        Ok((200, body.to_string().into_bytes()))
    }

    fn post(&mut self, url: &str, body: &Value, total: Duration) -> Result<(u16, Vec<u8>), String> {
        let mut w = self.0.borrow_mut();
        w.posts.push((url.to_owned(), body.clone()));
        if !w.up {
            return Err("connection refused".into());
        }
        if url.ends_with("/api/prompt") {
            let (code, answer) = w.prompt_answer.clone().unwrap_or((200, json!({})));
            let queued = match w.prompt_fails {
                Some(queued) => queued,
                None => code == 200,
            };
            if queued && !w.hide_queued {
                let id = body["prompt_id"].as_str().unwrap_or_default().to_owned();
                w.pending.push(id);
            }
            if w.prompt_fails.is_some() {
                return Err("timed out".into());
            }
            return Ok((code, answer.to_string().into_bytes()));
        }
        if url.ends_with("/cancel") && w.cancel_ms > 0 {
            let took = w.cancel_ms.min(total.as_millis() as u64);
            w.now += took;
            if took < w.cancel_ms || w.cancel_error {
                return Err("timed out".into());
            }
        }
        if w.cancel_error && url.ends_with("/cancel") {
            return Err("timed out".into());
        }
        if let Some(rest) = url.split("/api/jobs/").nth(1) {
            let id = rest.trim_end_matches("/cancel").to_owned();
            let known = w.pending.contains(&id) || w.running.contains(&id);
            w.pending.retain(|p| *p != id);
            w.running.retain(|p| *p != id);
            return Ok((200, json!({ "cancelled": known }).to_string().into_bytes()));
        }
        Ok((404, Vec::new()))
    }

    fn run(&mut self, method: &str, params: &Value) -> Result<Value, String> {
        let mut w = self.0.borrow_mut();
        w.run_calls.push((method.to_owned(), params.clone()));
        match method {
            "run.list" => Ok(json!({ "runs": w.runs })),
            "run.start" => {
                if !w.start_refusals.is_empty() {
                    return Err(w.start_refusals.remove(0));
                }
                let run = json!({ "id": format!("run{}", w.runs.len() + 1), "script": params["script"], "state": "running", "logBytes": 0, "owner": { "kind": "person" } });
                w.runs.push(run.clone());
                Ok(run)
            }
            "run.stop" => {
                for r in w.runs.iter_mut().filter(|r| r["id"] == params["run"]) {
                    r["state"] = json!("stopped");
                }
                Ok(json!({}))
            }
            "run.read" => Ok(json!({ "chunks": [{ "text": "Starting server\nTraceback: CUDA error\n" }] })),
            "run.forget" => {
                w.runs.retain(|r| r["id"] != params["run"]);
                Ok(json!({}))
            }
            other => Err(format!("unknown {other}")),
        }
    }

    fn now_ms(&mut self) -> u64 {
        self.0.borrow().now
    }

    fn sleep_ms(&mut self, ms: u64) {
        let mut w = self.0.borrow_mut();
        w.now += ms;
        if w.finish_on_sleep {
            let mut ids = std::mem::take(&mut w.running);
            ids.append(&mut w.pending);
            for (n, id) in ids.iter().enumerate() {
                w.done(id, &format!("papote_{:05}_.png", n + 1));
            }
        }
    }

    fn random(&mut self) -> u64 {
        let mut w = self.0.borrow_mut();
        w.random = w.random.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
        w.random
    }

    fn read_file(&mut self, name: &str) -> Result<Option<String>, String> {
        Ok(self.0.borrow().files.get(name).cloned())
    }

    fn write_file(&mut self, name: &str, text: &str) -> Result<(), String> {
        let mut w = self.0.borrow_mut();
        if w.fail_writes {
            return Err("the disk is full".into());
        }
        w.files.insert(name.to_owned(), text.to_owned());
        Ok(())
    }
}

/// A run of workflow `workflow` asked for by conversation `conversation` (the person's when
/// `None`), made at `created`, with `images`.
pub fn job(id: &str, workflow: &crate::workflow::Workflow, conversation: Option<&str>, created: u64, images: Vec<crate::jobs::Image>) -> crate::jobs::Job {
    crate::jobs::Job {
        id: id.into(),
        created,
        by: match conversation {
            Some(c) => crate::jobs::By::Agent { conversation: Some(c.into()), title: None },
            None => crate::jobs::By::Person,
        },
        workflow: workflow.id.clone(),
        workflow_name: workflow.name.clone(),
        prompt: "x".into(),
        width: None,
        height: None,
        steps: None,
        values: Default::default(),
        images,
        test: false,
        revision: Some(workflow.revision()),
    }
}

/// The `_meta` the host puts on a call from the tab.
pub fn person(mut params: Value) -> Value {
    params["_meta"] = json!({ "papote/actsForPerson": true });
    params
}
