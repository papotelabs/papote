//! What the plugin keeps in its data folder (`/data`, its own, never the workspace's): the
//! person's choices (`config.json`: ComfyUI's folder, the command that started it, whether an
//! agent may start it), the agent workflows (`workflows.json`) and the recent image runs
//! (`jobs.json`). Each file is written whole; one that no longer reads is taken as empty, and said
//! in the log, never in the way of the tab.

use crate::host::Host;
use crate::import::{from_stored, to_stored};
use crate::jobs::Job;
use crate::workflow::{BUILTIN_ID, Workflow, builtin};
use serde_json::{Value, json};

const CONFIG: &str = "config.json";
const WORKFLOWS: &str = "workflows.json";
const JOBS: &str = "jobs.json";
/// The runs kept, the newest; older ones go.
pub const MAX_JOBS: usize = 100;
/// The workflows the person may add, beside the built-in one.
pub const MAX_WORKFLOWS: usize = 20;

/// The command that started ComfyUI from the person's press: what an agent's start runs again.
#[derive(Debug, Clone, PartialEq)]
pub struct Launch {
    pub program: String,
    pub args: Vec<String>,
}

/// The person's choices.
#[derive(Debug, Clone, PartialEq)]
pub struct Config {
    /// ComfyUI's folder, as the person chose or confirmed it.
    pub folder: Option<String>,
    /// The command that started ComfyUI from that folder, once it did.
    pub launch: Option<Launch>,
    /// "Start it when an agent asks for an image": on unless the person turned it off.
    pub start_for_agents: bool,
    /// Where the ComfyUI that answered last runs from, as it said: offered, never used unconfirmed.
    pub found: Option<String>,
    /// ComfyUI's own folder (the one holding `models` and `output`), as it said last.
    pub comfy_dir: Option<String>,
    /// Its version, as it said last.
    pub version: Option<String>,
}

impl Default for Config {
    fn default() -> Self {
        Config { folder: None, launch: None, start_for_agents: true, found: None, comfy_dir: None, version: None }
    }
}

fn read_json(host: &mut dyn Host, name: &str) -> Value {
    match host.read_file(name) {
        Ok(Some(text)) => serde_json::from_str(&text).unwrap_or_else(|e| {
            eprintln!("comfyui: {name} does not read ({e}); taken as empty");
            Value::Null
        }),
        Ok(None) => Value::Null,
        Err(e) => {
            eprintln!("comfyui: {name} could not be read ({e}); taken as empty");
            Value::Null
        }
    }
}

fn write_json(host: &mut dyn Host, name: &str, value: &Value) -> Result<(), String> {
    host.write_file(name, &value.to_string()).map_err(|e| format!("Could not save the plugin's {name}: {e}"))
}

fn opt_text(v: &Value, key: &str, max: usize) -> Option<String> {
    v[key].as_str().filter(|s| !s.is_empty() && s.len() <= max).map(str::to_owned)
}

pub fn load_config(host: &mut dyn Host) -> Config {
    let v = read_json(host, CONFIG);
    let launch = v["launch"]["program"].as_str().map(|program| Launch {
        program: program.to_owned(),
        args: v["launch"]["args"].as_array().map(|a| a.iter().filter_map(Value::as_str).map(str::to_owned).take(16).collect()).unwrap_or_default(),
    });
    let folder = opt_text(&v, "folder", 1024).filter(|f| crate::comfy::check_folder(f).is_ok());
    // Only a command the plugin makes from the folder runs: a file edited by hand starts nothing else.
    let launch = launch.filter(|l| folder.as_deref().is_some_and(|f| crate::comfy::launches(f).contains(l)));
    Config {
        folder,
        launch,
        start_for_agents: v["startForAgents"].as_bool().unwrap_or(true),
        found: opt_text(&v, "found", 1024),
        comfy_dir: opt_text(&v, "comfyDir", 1024),
        version: opt_text(&v, "version", 60),
    }
}

pub fn save_config(host: &mut dyn Host, c: &Config) -> Result<(), String> {
    let launch = c.launch.as_ref().map(|l| json!({ "program": l.program, "args": l.args }));
    write_json(
        host,
        CONFIG,
        &json!({ "folder": c.folder, "launch": launch, "startForAgents": c.start_for_agents,
        "found": c.found, "comfyDir": c.comfy_dir, "version": c.version }),
    )
}

/// Every workflow, the built-in one first.
pub fn load_workflows(host: &mut dyn Host) -> Vec<Workflow> {
    let v = read_json(host, WORKFLOWS);
    let b = &v["builtin"];
    let mut out = vec![builtin(b["enabled"].as_bool().unwrap_or(true), b.get("lastTest").filter(|t| t.is_object()).cloned())];
    for w in v["workflows"].as_array().into_iter().flatten().take(MAX_WORKFLOWS) {
        match from_stored(w) {
            Some(wf) if wf.id != BUILTIN_ID && out.iter().all(|o| o.id != wf.id) => out.push(wf),
            _ => eprintln!("comfyui: a stored workflow does not read; left out"),
        }
    }
    out
}

pub fn save_workflows(host: &mut dyn Host, all: &[Workflow]) -> Result<(), String> {
    let builtin = all.iter().find(|w| w.builtin);
    let added: Vec<Value> = all.iter().filter(|w| !w.builtin).map(to_stored).collect();
    write_json(
        host,
        WORKFLOWS,
        &json!({
            "builtin": { "enabled": builtin.is_none_or(|b| b.enabled), "lastTest": builtin.and_then(|b| b.last_test.clone()) },
            "workflows": added,
        }),
    )
}

/// The recent runs, oldest first.
pub fn load_jobs(host: &mut dyn Host) -> Vec<Job> {
    let v = read_json(host, JOBS);
    v["jobs"].as_array().into_iter().flatten().filter_map(Job::from_stored).collect()
}

/// Saves `jobs`, keeping [`MAX_JOBS`]: the oldest that ended go first.
pub fn save_jobs(host: &mut dyn Host, jobs: &mut Vec<Job>) -> Result<(), String> {
    while jobs.len() > MAX_JOBS {
        let oldest = jobs.iter().position(Job::is_final).unwrap_or(0);
        jobs.remove(oldest);
    }
    write_json(host, JOBS, &json!({ "jobs": jobs.iter().map(Job::to_stored).collect::<Vec<_>>() }))
}
