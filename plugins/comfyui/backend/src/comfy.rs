//! ComfyUI the program: whether it answers, and starting and stopping it through the core's runs
//! (`run.*`, `capability:run`). The core decides who acts: the person from the tab (marked
//! `actsForPerson`, with `run.person`), or an agent during its tool call, under its conversation's
//! approval mode. The plugin only ever runs a command made of fixed names under the folder the
//! person chose (no shell, nothing from ComfyUI's answers), and stops only the run it started: a
//! ComfyUI started elsewhere (a terminal, its own launcher) is never stopped from here.

use crate::api::{self, BASE, Stats, is_absolute, plain_path};
use crate::host::Host;
use crate::store::Launch;
use serde_json::{Value, json};
use std::time::Duration;

/// The script name of ComfyUI's run in the core's table: one live run of it at a time.
pub const SCRIPT: &str = "ComfyUI";
/// The `run.*` version the plugin speaks.
const RUN_API: u64 = 1;
/// How long asking whether ComfyUI answers may take: it is on this machine.
const UP_WAIT: Duration = Duration::from_secs(3);

/// A folder the person may choose: absolute, no `..`, not a network path, not a drive's root.
pub fn check_folder(folder: &str) -> Result<(), String> {
    let f = folder.trim();
    if f.is_empty() || f.len() > 1024 || !is_absolute(f) || !plain_path(f) || f.contains('"') {
        return Err("Give ComfyUI's folder as a whole path on this computer, such as C:\\ComfyUI_windows_portable, with no .. in it.".into());
    }
    let root = f.trim_end_matches(['\\', '/']);
    if root.is_empty() || (root.len() == 2 && root.ends_with(':')) {
        return Err("A drive's root is not ComfyUI's folder: choose the folder that holds it.".into());
    }
    Ok(())
}

/// The folder without trailing separators, and the separator it uses.
fn parts(folder: &str) -> (String, &'static str) {
    let f = folder.trim().trim_end_matches(['\\', '/']).to_owned();
    let windows = f.as_bytes().get(1) == Some(&b':');
    (f, if windows { "\\" } else { "/" })
}

/// The commands that start ComfyUI from `folder`, the most likely first: the Windows portable
/// build (`python_embeded` beside `ComfyUI`), then a checkout with its own virtual environment.
/// Each is the program's whole path and its arguments; ComfyUI finds its models from `main.py`'s
/// place, whatever folder it runs in.
pub fn launches(folder: &str) -> Vec<Launch> {
    let (f, sep) = parts(folder);
    let p = |rest: &[&str]| format!("{f}{sep}{}", rest.join(sep));
    let common = ["--disable-auto-launch".to_owned()];
    if sep == "\\" {
        let mut portable = vec!["-s".to_owned(), p(&["ComfyUI", "main.py"]), "--windows-standalone-build".to_owned()];
        portable.extend(common.clone());
        let venv = |dir: &str| Launch { program: p(&[dir, "Scripts", "python.exe"]), args: [vec![p(&["main.py"])], common.to_vec()].concat() };
        vec![Launch { program: p(&["python_embeded", "python.exe"]), args: portable }, venv(".venv"), venv("venv")]
    } else {
        let venv = |dir: &str| Launch { program: p(&[dir, "bin", "python"]), args: [vec![p(&["main.py"])], common.to_vec()].concat() };
        vec![venv(".venv"), venv("venv")]
    }
}

/// The command as the person reads it, from the folder: `python_embeded\python.exe -s ComfyUI\main.py …`.
pub fn shown(launch: &Launch, folder: &str) -> String {
    let (f, sep) = parts(folder);
    let prefix = format!("{f}{sep}");
    let short = |s: &str| s.strip_prefix(&prefix).unwrap_or(s).to_owned();
    std::iter::once(short(&launch.program)).chain(launch.args.iter().map(|a| short(a))).collect::<Vec<_>>().join(" ")
}

/// ComfyUI's state, or why it does not answer.
pub fn stats(host: &mut dyn Host) -> Result<Stats, String> {
    stats_in(host, UP_WAIT)
}

/// [`stats`] within `total`.
pub fn stats_in(host: &mut dyn Host, total: Duration) -> Result<Stats, String> {
    match host.get(&format!("{BASE}/api/system_stats"), 256 * 1024, total.min(UP_WAIT)) {
        Ok((200, body)) => api::parse_stats(&body),
        Ok((code, _)) => Err(format!("something at {} answered HTTP {code}, not as ComfyUI does", api::ADDRESS)),
        Err(e) => Err(e),
    }
}

/// Where the running ComfyUI is installed: its own folder (with `models`) and the one to start it from.
pub fn install(host: &mut dyn Host, portable: bool) -> Option<(String, String)> {
    match host.get(&format!("{BASE}/internal/folder_paths"), 256 * 1024, UP_WAIT) {
        Ok((200, body)) => api::parse_install(&body, portable),
        _ => None,
    }
}

/// ComfyUI's run in the core's table, as the core lists it: `{ id, state, exitCode?, logBytes, owner }`.
pub fn our_run(host: &mut dyn Host) -> Option<Value> {
    let list = host.run("run.list", &json!({ "v": RUN_API })).ok()?;
    let runs = list["runs"].as_array()?;
    runs.iter().rev().find(|r| r["script"] == SCRIPT).cloned()
}

/// Whether the core's record says the run lives.
pub fn is_live(run: &Value) -> bool {
    matches!(run["state"].as_str(), Some("running" | "stopping"))
}

/// Starts `launch` as ComfyUI's run: for whoever the call serves, the core says.
pub fn start(host: &mut dyn Host, launch: &Launch) -> Result<Value, String> {
    host.run("run.start", &json!({ "v": RUN_API, "script": SCRIPT, "program": launch.program, "args": launch.args })).map_err(|why| {
        // Papote keeps runs per workspace folder; ComfyUI's own folder may be anywhere.
        if why.contains("has no folder") {
            "Papote starts programs only in a workspace with a folder: choose a folder for this workspace in its settings, or start ComfyUI yourself."
                .to_owned()
        } else {
            why
        }
    })
}

/// Whether a start's refusal says the program is not there, so the next command may be tried.
pub fn is_missing(why: &str) -> bool {
    why.contains("was not found")
}

/// Stops ComfyUI's run `id`; the core waits for its whole tree to end.
pub fn stop(host: &mut dyn Host, id: &str) -> Result<Value, String> {
    host.run("run.stop", &json!({ "v": RUN_API, "run": id }))
}

/// The last lines ComfyUI printed in run `run` (its record), at most `n`, for why it ended.
pub fn last_lines(host: &mut dyn Host, run: &Value, n: usize) -> Vec<String> {
    let Some(id) = run["id"].as_str() else { return Vec::new() };
    let end = run["logBytes"].as_u64().unwrap_or(0);
    let Ok(read) = host.run("run.read", &json!({ "v": RUN_API, "run": id, "cursor": end.saturating_sub(4096), "maxBytes": 4096 })) else { return Vec::new() };
    let text: String = read["chunks"].as_array().into_iter().flatten().filter_map(|c| c["text"].as_str()).collect();
    let lines: Vec<String> = text.lines().map(|l| api::cut(l, 200)).filter(|l| !l.is_empty()).collect();
    lines[lines.len().saturating_sub(n)..].to_vec()
}

/// Drops an ended run from the core's table once it was read.
pub fn forget(host: &mut dyn Host, run: &Value) {
    if let Some(id) = run["id"].as_str() {
        let _ = host.run("run.forget", &json!({ "v": RUN_API, "run": id }));
    }
}

/// Where ComfyUI saves its images: `--output-directory` when it was started with one, else
/// `output` in its own folder. `None` when neither is known, and for a relative
/// `--output-directory`: ComfyUI takes it from its working folder, which it does not say.
pub fn output_dir(stats: Option<&Stats>, comfy_dir: Option<&str>) -> Option<String> {
    if let Some(dir) = stats.and_then(|s| s.output_dir.clone()) {
        return (is_absolute(&dir) && plain_path(&dir) && dir.len() <= 1024).then_some(dir);
    }
    let (f, sep) = parts(comfy_dir?);
    Some(format!("{f}{sep}output"))
}

/// The whole path of `file` under `output`.
pub fn file_path(output: &str, file: &api::FileRef) -> String {
    let (f, sep) = parts(output);
    let mut path = f;
    for part in file.subfolder.split(['/', '\\']).filter(|p| !p.is_empty()) {
        path.push_str(sep);
        path.push_str(part);
    }
    format!("{path}{sep}{}", file.filename)
}

#[cfg(test)]
#[path = "comfy_tests.rs"]
mod tests;
