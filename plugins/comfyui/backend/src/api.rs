//! ComfyUI's local HTTP API as this plugin reads it, at `http://127.0.0.1:8188` and nowhere else:
//! `/api/system_stats` (is it up, its version, the VRAM), `/api/queue` (what runs and waits),
//! `/api/history/{id}` (how a prompt ended, its images), `/internal/folder_paths` (where it is
//! installed), and the bodies of `/api/prompt`'s refusals. Every answer is untrusted: only what is
//! needed is kept, bounded, and a file name is checked before it goes into a URL or a path.

use serde_json::{Map, Value};

/// The one origin the grant names, for `network` and `embed`.
pub const BASE: &str = "http://127.0.0.1:8188";
/// How the address is shown.
pub const ADDRESS: &str = "127.0.0.1:8188";
/// The `client_id` the plugin's prompts carry, so they are told from the person's in the queue.
pub const CLIENT_ID: &str = "papote-comfyui";
/// The most of an answer read, but an image's.
pub const MAX_BODY: usize = 4 * 1024 * 1024;
/// The longest text kept from an answer (an error, a version).
const MAX_TEXT: usize = 300;

/// What `/api/system_stats` says.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Stats {
    pub version: Option<String>,
    /// The first device's VRAM, total and free, in bytes.
    pub vram_total: Option<u64>,
    pub vram_free: Option<u64>,
    /// Started from the Windows portable build (`embedded_python`).
    pub portable: bool,
    /// `--output-directory`, when ComfyUI was started with one.
    pub output_dir: Option<String>,
}

/// One of ComfyUI's output files, as its history names it.
#[derive(Debug, Clone, PartialEq)]
pub struct FileRef {
    pub filename: String,
    pub subfolder: String,
    pub kind: String,
}

/// How a prompt ended, from its history.
#[derive(Debug, Clone, PartialEq)]
pub enum Ended {
    Done { files: Vec<FileRef>, started: Option<u64>, ended: Option<u64> },
    Failed(String),
    Cancelled,
}

/// What `/api/queue` holds: the prompt ids running and waiting, the waiting in their order.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Queue {
    pub running: Vec<String>,
    pub pending: Vec<String>,
}

fn object(body: &[u8], what: &str) -> Result<Map<String, Value>, String> {
    match serde_json::from_slice::<Value>(body) {
        Ok(Value::Object(map)) => Ok(map),
        Ok(_) => Err(format!("ComfyUI's {what} answer is not a JSON object")),
        Err(e) => Err(format!("ComfyUI's {what} answered no JSON ({e})")),
    }
}

/// At most `max` characters, an ellipsis after when cut; control characters as spaces.
pub fn cut(s: &str, max: usize) -> String {
    let clean: String = s.trim().chars().map(|c| if c.is_control() { ' ' } else { c }).collect();
    match clean.char_indices().nth(max) {
        Some((at, _)) => format!("{}…", &clean[..at]),
        None => clean,
    }
}

fn text(v: &Value, key: &str) -> Option<String> {
    v.get(key).and_then(Value::as_str).map(|s| cut(s, MAX_TEXT)).filter(|s| !s.is_empty())
}

/// `/api/system_stats`.
pub fn parse_stats(body: &[u8]) -> Result<Stats, String> {
    let answer = Value::Object(object(body, "/api/system_stats")?);
    let system = &answer["system"];
    let version = text(system, "comfyui_version");
    if version.is_none() && system.is_null() {
        return Err("what answers at 127.0.0.1:8188 does not look like ComfyUI (no system in /api/system_stats)".into());
    }
    let device = answer["devices"].as_array().and_then(|d| d.first()).cloned().unwrap_or(Value::Null);
    let argv: Vec<&str> = system["argv"].as_array().map(|a| a.iter().filter_map(Value::as_str).collect()).unwrap_or_default();
    // As argparse reads it: `--output-directory PATH` or `--output-directory=PATH`, the last one given.
    let mut output_dir = None;
    for (i, a) in argv.iter().enumerate() {
        if *a == "--output-directory" {
            output_dir = argv.get(i + 1).copied();
        } else if let Some(path) = a.strip_prefix("--output-directory=") {
            output_dir = Some(path);
        }
    }
    // Kept as given, checked where it is used: one that is not plain is unknown, not absent.
    let output_dir = output_dir.map(|s| s.chars().take(1025).collect());
    Ok(Stats {
        version,
        vram_total: device["vram_total"].as_u64(),
        vram_free: device["vram_free"].as_u64(),
        portable: system["embedded_python"].as_bool().unwrap_or(false),
        output_dir,
    })
}

/// A queue entry's prompt id: `[number, id, prompt, extra, outputs]`.
fn entry_id(entry: &Value) -> Option<(f64, String)> {
    let list = entry.as_array()?;
    let number = list.first()?.as_f64().unwrap_or(0.0);
    let id = list.get(1)?.as_str()?;
    is_prompt_id(id).then(|| (number, id.to_owned()))
}

/// `/api/queue`.
pub fn parse_queue(body: &[u8]) -> Result<Queue, String> {
    let answer = object(body, "/api/queue")?;
    let ids =
        |key: &str| -> Vec<(f64, String)> { answer.get(key).and_then(Value::as_array).map(|l| l.iter().filter_map(entry_id).collect()).unwrap_or_default() };
    let mut pending = ids("queue_pending");
    pending.sort_by(|a, b| a.0.total_cmp(&b.0));
    Ok(Queue { running: ids("queue_running").into_iter().map(|(_, id)| id).collect(), pending: pending.into_iter().map(|(_, id)| id).collect() })
}

/// A ComfyUI prompt id: a UUID in its canonical lowercase form, the only shape put in a URL.
pub fn is_prompt_id(id: &str) -> bool {
    let b = id.as_bytes();
    b.len() == 36
        && b.iter().enumerate().all(|(i, c)| match i {
            8 | 13 | 18 | 23 => *c == b'-',
            _ => c.is_ascii_digit() || (b'a'..=b'f').contains(c),
        })
}

/// `/api/history/{id}`'s entry for `id`: `None` while it has none (it waits or runs).
pub fn parse_history(body: &[u8], id: &str) -> Result<Option<Ended>, String> {
    let answer = object(body, "/api/history")?;
    let Some(entry) = answer.get(id) else { return Ok(None) };
    let status = &entry["status"];
    let mut started = None;
    let mut ended = None;
    let mut failure = None;
    let mut interrupted = false;
    for message in status["messages"].as_array().into_iter().flatten() {
        let (Some(name), Some(data)) = (message.get(0).and_then(Value::as_str), message.get(1)) else { continue };
        let at = data["timestamp"].as_u64();
        match name {
            "execution_start" => started = at,
            "execution_success" => ended = at,
            "execution_interrupted" => {
                ended = at;
                interrupted = true;
            }
            "execution_error" => {
                ended = at;
                let node = text(data, "node_type").unwrap_or_else(|| "a node".into());
                let why = text(data, "exception_message").unwrap_or_else(|| "no reason given".into());
                failure = Some(format!("{node} failed: {why}"));
            }
            _ => {}
        }
    }
    if interrupted {
        return Ok(Some(Ended::Cancelled));
    }
    if let Some(why) = failure {
        return Ok(Some(Ended::Failed(why)));
    }
    if status["status_str"].as_str() == Some("error") {
        return Ok(Some(Ended::Failed("ComfyUI ended the prompt with an error".into())));
    }
    let mut files = Vec::new();
    for node in entry["outputs"].as_object().into_iter().flat_map(Map::values) {
        for image in node["images"].as_array().into_iter().flatten() {
            if let Some(file) = file_ref(image).filter(|f| f.kind == "output") {
                files.push(file);
            }
        }
    }
    Ok(Some(Ended::Done { files, started, ended }))
}

/// An output file named by ComfyUI, refused unless its name and folder are plain.
pub fn file_ref(v: &Value) -> Option<FileRef> {
    let filename = v["filename"].as_str()?;
    let subfolder = v["subfolder"].as_str().unwrap_or("");
    let kind = v["type"].as_str().unwrap_or("output");
    let plain_name = !filename.is_empty() && filename.len() <= 255 && !filename.contains(['/', '\\', ':']) && filename != "." && filename != "..";
    let plain_sub = subfolder.len() <= 255 && (subfolder.is_empty() || plain_path(subfolder) && !is_absolute(subfolder) && !subfolder.contains(':'));
    (plain_name && plain_sub && matches!(kind, "output" | "temp") && !filename.chars().any(char::is_control)).then(|| FileRef {
        filename: filename.to_owned(),
        subfolder: subfolder.to_owned(),
        kind: kind.to_owned(),
    })
}

/// No `..` segment, no control character, not a network path.
pub fn plain_path(p: &str) -> bool {
    !p.is_empty() && !p.chars().any(char::is_control) && !p.split(['/', '\\']).any(|s| s == "..") && !p.starts_with("\\\\") && !p.starts_with("//")
}

/// `C:\…`, `C:/…` or `/…`.
pub fn is_absolute(p: &str) -> bool {
    let b = p.as_bytes();
    p.starts_with('/') || (b.len() >= 3 && b[0].is_ascii_alphabetic() && b[1] == b':' && matches!(b[2], b'\\' | b'/'))
}

/// The URL of `file` in ComfyUI's `/api/view`: as a WebP preview (`preview`), or the file itself.
pub fn view_url(file: &FileRef, preview: bool) -> String {
    let mut url = format!("{BASE}/api/view?filename={}&type={}", encode(&file.filename), encode(&file.kind));
    if !file.subfolder.is_empty() {
        url.push_str(&format!("&subfolder={}", encode(&file.subfolder)));
    }
    if preview {
        url.push_str("&preview=webp;90");
    }
    url
}

/// Percent-encodes all but the unreserved characters.
pub fn encode(s: &str) -> String {
    s.bytes()
        .map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => char::from(b).to_string(),
            _ => format!("%{b:02X}"),
        })
        .collect()
}

/// Where ComfyUI is installed, from `/internal/folder_paths` (`{ "checkpoints": ["…\\models\\checkpoints", …] }`):
/// the folder holding its `models` folder (ComfyUI's own), and the folder to start it from: the
/// one above for the portable build (`python_embeded` beside `ComfyUI`), the same one otherwise.
pub fn parse_install(body: &[u8], portable: bool) -> Option<(String, String)> {
    let answer = object(body, "/internal/folder_paths").ok()?;
    for (key, paths) in &answer {
        // `{ key: [paths] }`; a build that sends `[[paths], [extensions]]` is read too.
        let items = paths.as_array().into_iter().flatten();
        let flat = items.flat_map(|p| if p.is_array() { p.as_array().into_iter().flatten().collect::<Vec<_>>() } else { vec![p] });
        for path in flat.filter_map(Value::as_str).take(4) {
            if !is_absolute(path) || !plain_path(path) || path.len() > 1024 {
                continue;
            }
            let parts: Vec<&str> = path.split(['/', '\\']).collect();
            let n = parts.len();
            if n >= 3 && parts[n - 1].eq_ignore_ascii_case(key) && parts[n - 2].eq_ignore_ascii_case("models") {
                let sep = if path.contains('\\') { "\\" } else { "/" };
                let base = parts[..n - 2].join(sep);
                let start = if portable && n >= 4 { parts[..n - 3].join(sep) } else { base.clone() };
                if base.is_empty() || start.is_empty() {
                    return None;
                }
                return Some((base, start));
            }
        }
    }
    None
}

/// `/api/prompt`'s refusal (HTTP 400) in plain words: the error, then each node's, at most four.
pub fn prompt_refusal(body: &[u8]) -> String {
    let Ok(answer) = object(body, "/api/prompt") else { return "ComfyUI refused the workflow and said nothing more".into() };
    let answer = Value::Object(answer);
    let mut parts = Vec::new();
    if let Some(m) = text(&answer["error"], "message") {
        parts.push(m);
    }
    for (id, node) in answer["node_errors"].as_object().into_iter().flatten().take(4) {
        let class = text(node, "class_type").unwrap_or_else(|| "node".into());
        for e in node["errors"].as_array().into_iter().flatten().take(2) {
            let what = text(e, "details").or_else(|| text(e, "message")).unwrap_or_default();
            parts.push(format!("node {} ({class}): {what}", cut(id, 20)));
        }
    }
    if parts.is_empty() {
        return "ComfyUI refused the workflow and said nothing more".into();
    }
    cut(&parts.join("; "), 900)
}

#[cfg(test)]
#[path = "api_tests.rs"]
mod tests;
