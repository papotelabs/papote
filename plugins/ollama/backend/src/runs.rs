//! The `ollama` program, started through the core's runs (`run.*`, `capability:run`), as the
//! ComfyUI plugin starts ComfyUI: `ollama serve` when Ollama is not running, `ollama pull <name>`
//! to download (a run outlives the plugin's calls, its process and the tab), `ollama run <name>`
//! for a load that outlasts a handler, `ollama rm <name>` to delete. The core starts a run only
//! for the person's view (the tab is `actsForPerson`, with `run.person`); a timer may only list,
//! read and forget. `ollama` is a bare name: the core looks for it on the person's `PATH`
//! (Ollama's installer puts it there), never in a folder of the plugin's choosing. Papote ends
//! its runs when it closes, so an Ollama it started stops with it.
//!
//! Every run gets `OLLAMA_HOST` set to the server the tab reads ([`BASE_URL`]): `serve` listens
//! there, on this computer only, and `pull`, `run` and `rm` talk to it, whatever the person's
//! `OLLAMA_HOST` says.
//!
//! **Stop only what this workspace started.** The core keeps runs per workspace: an Ollama that
//! answers while this workspace has no live `serve` run was started elsewhere (the Ollama app, a
//! terminal, another workspace of Papote's): it is never stopped from here.

use crate::api::BASE_URL;
use crate::host::Host;
use serde_json::{Value, json};

/// The `run.*` version the plugin speaks.
const RUN_API: u64 = 1;
/// The program, found on the `PATH`.
pub const PROGRAM: &str = "ollama";
/// The scripts: one live run of each at a time.
pub const SERVE: &str = "Ollama";
pub const PULL: &str = "Ollama download";
pub const REMOVE: &str = "Ollama delete";
pub const LOAD: &str = "Ollama load";

/// Who started the Ollama that answers.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Origin {
    /// This plugin's live `serve` run in this workspace, started at this time (ms).
    Papote {
        run: String,
        started_at: Option<u64>,
    },
    /// Not started from this workspace (maybe from another one): it is never stopped from here.
    Outside,
    /// The runs could not be listed (a view that does not act for the person, a refusal).
    Unknown,
}

impl Origin {
    pub fn word(&self) -> &'static str {
        match self {
            Origin::Papote { .. } => "papote",
            Origin::Outside => "outside",
            Origin::Unknown => "unknown",
        }
    }
}

/// The runs of the plugin, oldest first, as the core lists them: `{ id, script, state,
/// exitCode?, logBytes, startedAt, … }`.
pub fn list(host: &mut dyn Host) -> Result<Vec<Value>, String> {
    let answer = host.run("run.list", &json!({ "v": RUN_API }))?;
    Ok(answer["runs"].as_array().cloned().unwrap_or_default())
}

/// Whether the core's record says the run lives.
pub fn is_live(run: &Value) -> bool {
    matches!(run["state"].as_str(), Some("running" | "stopping"))
}

/// The newest live run of `script`.
pub fn live<'a>(runs: &'a [Value], script: &str) -> Option<&'a Value> {
    runs.iter()
        .rev()
        .find(|r| r["script"] == script && is_live(r))
}

/// The newest run of `script` with id `id`.
pub fn by_id<'a>(runs: &'a [Value], id: &str) -> Option<&'a Value> {
    runs.iter().find(|r| r["id"] == id)
}

/// Who started the Ollama that answers, from the runs (`None`: they could not be listed).
pub fn origin(runs: Option<&[Value]>) -> Origin {
    let Some(runs) = runs else {
        return Origin::Unknown;
    };
    match live(runs, SERVE) {
        Some(run) => Origin::Papote {
            run: run["id"].as_str().unwrap_or_default().to_owned(),
            started_at: run["startedAt"].as_u64(),
        },
        None => Origin::Outside,
    }
}

/// Starts `ollama <args>` as a run of `script`, for the person, against the tab's server.
pub fn start(host: &mut dyn Host, script: &str, args: &[&str]) -> Result<Value, String> {
    host.run(
        "run.start",
        &json!({ "v": RUN_API, "script": script, "program": PROGRAM, "args": args, "env": { "OLLAMA_HOST": BASE_URL } }),
    )
    .map_err(|why| explain(&why))
}

/// Whether the core's refusal says run `id` is not in its table (`run.read: no run <id>`):
/// Papote restarted, or the run was forgotten. Reading it again never finds it.
pub fn is_gone(why: &str, id: &str) -> bool {
    why.trim_end().ends_with(&format!("no run {id}"))
}

/// A refusal of `run.start` in the person's words.
pub fn explain(why: &str) -> String {
    if is_missing(why) {
        "The ollama program was not found on your PATH: install Ollama from ollama.com/download, then try again.".into()
    } else if why.contains("no folder") || why.contains("has no folder") {
        "Papote starts programs only in a workspace with a folder: choose a folder for this workspace in its settings, or start Ollama yourself.".into()
    } else {
        why.to_owned()
    }
}

/// Whether a start's refusal says `ollama` is not installed (not on the `PATH`).
pub fn is_missing(why: &str) -> bool {
    why.contains("was not found")
}

/// Stops run `id`; the core waits for its whole tree to end.
pub fn stop(host: &mut dyn Host, id: &str) -> Result<Value, String> {
    host.run("run.stop", &json!({ "v": RUN_API, "run": id }))
}

/// Run `id`'s log after `cursor`, at most `max` bytes, and its record:
/// `{ chunks: [{ text }], cursor, run }`.
pub fn read(host: &mut dyn Host, id: &str, cursor: u64, max: u64) -> Result<Value, String> {
    host.run(
        "run.read",
        &json!({ "v": RUN_API, "run": id, "cursor": cursor, "maxBytes": max }),
    )
}

/// The text of a read's chunks, joined.
pub fn text_of(read: &Value) -> String {
    read["chunks"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|c| c["text"].as_str())
        .collect()
}

/// Drops an ended run from the core's table once it was read; a failure leaves it, harmless.
pub fn forget(host: &mut dyn Host, id: &str) {
    let _ = host.run("run.forget", &json!({ "v": RUN_API, "run": id }));
}
