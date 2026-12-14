//! `file:` links (wiki: Core slot handlers › The `file:` link; Files plugin › `file:` links):
//! Files' own resolver, the `shell.link` handler `links.resolve { workspace, links }`, and the
//! routes of the Files tab that the palette's results and the links share.
//!
//! Syntax: `file:<path>[#<from>[-<to>]]`, `<path>` relative to the workspace folder, `\` read as
//! `/`, `%XX` decoded; a leading `/`, a drive letter or `..` out of the folder is `forbidden`.
//! Route: `/w/<ws>/files/<each segment percent-encoded>[?line=<from>[-<to>]]` (a Markdown file
//! without lines: `?view=text`, as the tab would show it Rendered), target
//! `{ lines }`. One `stat` per link (and a listing of each folder on the way, once per batch,
//! for the real letter case on a case-insensitive disk); no file is read.
//!
//! Not built: `base`, the root of the conversation that wrote the link (its worktree,
//! `.papote/work/<slug>`), which the core sends: it is accepted and not applied yet, so a link
//! resolves in the root the call names (the workspace folder for the core's call; Files plugin ›
//! `file:` links). The `preview` (the core does not relay it yet).

use crate::kind::kind_of;
use crate::workspace::{Workspace, normalize};
use papote_plugin_sdk::Args;
use serde_json::{Value, json};
use std::collections::HashMap;

/// At most this many links a call, as the core sends them.
pub const MAX_LINKS: usize = 200;

/// A segment of a route, percent-encoded: all but `A-Z a-z 0-9 - . _ ~`.
pub fn encode(segment: &str) -> String {
    let mut out = String::with_capacity(segment.len());
    for b in segment.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'.' | b'_' | b'~') {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

/// The `file:` link of a workspace path, at line `line` when given: only what [`parse`] would
/// read otherwise is escaped (`%`, `#`, `\` and control characters), so the link stays readable
/// where a person or an agent sees it. The view's `fileUri` (views/util.ts) writes the same.
pub fn file_link(path: &str, line: Option<usize>) -> String {
    let mut out = String::from("file:");
    for c in path.chars() {
        if matches!(c, '%' | '#' | '\\') || c.is_ascii_control() {
            out.push_str(&format!("%{:02X}", c as u32));
        } else {
            out.push(c);
        }
    }
    if let Some(n) = line {
        out.push_str(&format!("#{n}"));
    }
    out
}

/// `%XX` decoded; `None` for a malformed escape or bytes that are not UTF-8.
pub fn decode(s: &str) -> Option<String> {
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' {
            let hex = s.get(i + 1..i + 3)?;
            out.push(u8::from_str_radix(hex, 16).ok()?);
            i += 3;
        } else {
            out.push(bytes[i]);
            i += 1;
        }
    }
    String::from_utf8(out).ok()
}

/// The Files tab's address of `path` (a file or folder of the workspace, `/`-separated).
pub fn route(workspace: &str, path: &str) -> String {
    let mut r = format!("/w/{}/files", encode(workspace));
    for seg in path.split('/').filter(|s| !s.is_empty()) {
        r.push('/');
        r.push_str(&encode(seg));
    }
    r
}

/// The file an address of the Files tab names (`/w/dev/files/src/main.rs?line=3` gives
/// `src/main.rs`), or `None` for another address or the tab's root.
pub fn path_of_route(workspace: &str, route: &str) -> Option<String> {
    let rest = route.strip_prefix(&format!("/w/{}/files/", encode(workspace)))?;
    let rest = rest.split(['?', '#']).next().unwrap_or_default();
    let segs: Option<Vec<String>> = rest.split('/').filter(|s| !s.is_empty()).map(decode).collect();
    let segs = segs?;
    (!segs.is_empty()).then(|| segs.join("/"))
}

/// A link taken apart: its path and its lines.
#[derive(Debug, PartialEq)]
pub struct FileLink {
    pub path: String,
    pub lines: Option<(usize, usize)>,
}

/// Parses `file:<path>[#<from>[-<to>]]`: `Err((code, message))` when it cannot be opened.
pub fn parse(link: &str) -> Result<FileLink, (&'static str, String)> {
    let invalid = |why: &str| ("invalid", format!("{link}: {why}"));
    let rest = link.strip_prefix("file:").ok_or_else(|| invalid("not a file: link"))?;
    let (path, fragment) = match rest.split_once('#') {
        Some((p, f)) => (p, Some(f)),
        None => (rest, None),
    };
    let path = decode(path).ok_or_else(|| invalid("a malformed %-escape"))?.replace('\\', "/");
    if path.trim().is_empty() {
        return Err(invalid("no path"));
    }
    if path.chars().any(char::is_control) {
        return Err(invalid("a control character in the path"));
    }
    let Some(parts) = normalize(&path) else {
        return Err(("forbidden", format!("{link}: outside the workspace folder, which is all Files may open")));
    };
    let lines = match fragment.filter(|f| !f.is_empty()) {
        None => None,
        Some(f) => {
            let f = f.strip_prefix('L').unwrap_or(f);
            let (a, b) = f.split_once('-').unwrap_or((f, f));
            match (a.parse::<usize>(), b.strip_prefix('L').unwrap_or(b).parse::<usize>()) {
                (Ok(from), Ok(to)) if from >= 1 && to >= from => Some((from, to)),
                _ => return Err(invalid("the part after # must be a line or a range such as 16-17")),
            }
        }
    };
    Ok(FileLink { path: parts.join("/"), lines })
}

/// The icon of a file by its extension, a Lucide name among those the shell draws (an unknown
/// name draws a placeholder).
pub fn icon_of(path: &str, dir: bool) -> &'static str {
    if dir {
        return "folder";
    }
    kind_of(path).icon
}

/// Whether the tab shows `path` Rendered by default (views/markdown.ts, `MARKDOWN_EXTENSIONS`): a
/// `file:` link to it opens it as Text, where lines are.
pub fn is_markdown(path: &str) -> bool {
    kind_of(path).markdown
}

/// The names in each folder of the workspace, read once per batch.
#[derive(Default)]
struct Listings(HashMap<String, Option<Vec<String>>>);

impl Listings {
    /// The real letter case of `path`, segment by segment: the name on disk that equals the
    /// segment, or failing that the one equal ignoring case (a case-insensitive disk).
    fn canonical(&mut self, ws: &Workspace, path: &str) -> String {
        let mut done = String::new();
        for seg in path.split('/') {
            let names = self.0.entry(done.clone()).or_insert_with(|| {
                std::fs::read_dir(if done.is_empty() { ws.root.clone() } else { ws.root.join(&done) })
                    .ok()
                    .map(|rd| rd.filter_map(Result::ok).map(|e| e.file_name().to_string_lossy().into_owned()).collect())
            });
            let real = names.as_ref().and_then(|n| {
                let lower = seg.to_lowercase();
                n.iter().find(|x| *x == seg).or_else(|| n.iter().find(|x| x.to_lowercase() == lower))
            });
            let seg = real.map(String::as_str).unwrap_or(seg);
            done = if done.is_empty() { seg.to_owned() } else { format!("{done}/{seg}") };
        }
        done
    }
}

/// One link resolved: `{ route, target?, title, icon }` or `{ error, message }`.
fn resolve_one(ws: &Workspace, workspace: &str, listings: &mut Listings, link: &Value) -> Value {
    let Some(link) = link.as_str() else {
        return json!({ "error": "invalid", "message": "a link must be text" });
    };
    let parsed = match parse(link) {
        Ok(p) => p,
        Err((code, message)) => return json!({ "error": code, "message": message }),
    };
    if ws.check().is_err() {
        return json!({ "error": "unavailable", "message": "the workspace folder is missing" });
    }
    // `parse` has refused a path that leaves the workspace; `resolve` is the one way to it all
    // the same, as for every other stat of Files.
    let target = match ws.resolve(&parsed.path) {
        Ok(t) => t,
        Err(message) => return json!({ "error": "forbidden", "message": message }),
    };
    let meta = match std::fs::metadata(&target.abs) {
        Ok(m) => m,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            return json!({ "error": "not-found", "message": format!("{} is not in the workspace folder (deleted or moved?)", parsed.path) });
        }
        Err(e) => return json!({ "error": "unavailable", "message": format!("{}: {e}", parsed.path) }),
    };
    let dir = meta.is_dir();
    let path = if parsed.path.is_empty() {
        String::new()
    } else {
        listings.canonical(ws, &parsed.path)
    };
    let name = path.rsplit('/').next().filter(|n| !n.is_empty()).unwrap_or("Files");
    let mut route = route(workspace, &path);
    let mut answer = json!({ "icon": icon_of(&path, dir) });
    let title = match (dir, parsed.lines) {
        (true, _) => format!("{name}/"),
        (false, Some((from, to))) => {
            let lines = if from == to { from.to_string() } else { format!("{from}-{to}") };
            route.push_str(&format!("?line={lines}"));
            answer["target"] = json!({ "lines": lines });
            format!("{name}:{lines}")
        }
        (false, None) => {
            if is_markdown(&path) {
                route.push_str("?view=text");
            }
            name.to_owned()
        }
    };
    answer["route"] = json!(route);
    answer["title"] = json!(title);
    answer
}

/// `links.resolve { workspace, links }`: one result per link, in the order asked.
pub fn resolve(ws: &Workspace, params: &Value) -> Result<Value, String> {
    let args = Args::new(params);
    args.only_for(&["workspace", "links", "conversation", "base"], "this tool")?;
    let workspace = args.string("workspace")?;
    let links = params["links"].as_array().ok_or("links must be a list")?;
    if links.len() > MAX_LINKS {
        return Err(format!("at most {MAX_LINKS} links a call"));
    }
    let mut listings = Listings::default();
    let results: Vec<Value> = links.iter().map(|l| resolve_one(ws, workspace, &mut listings, l)).collect();
    Ok(json!({ "results": results }))
}
