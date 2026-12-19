//! The editor's extension points and the save chain, Files' side (wiki: Code editor widget ›
//! Extension points and "As built: stage E4"; Plugin runtime › As built: `slot.call`): the widget
//! calls `editor.extend` (the saved text) and `editor.live` (the unsaved text); Files calls the
//! contributors of its slots through the core's `slot.call` and relays their items. The widget
//! never reaches another plugin, and neither does Files: only the core does, for a slot's owner.
//!
//! **Timing.** Files' handler call has 15 s; each `slot.call` ends within 10 s; Files' backend is
//! serial. `.extend` makes one `slot.call`. `.live` asks up to five slots, one after another, so
//! it starts another `slot.call` only while [`START_WITHIN`] has not passed since the request:
//! the last one started then ends by 4 + 10 = 14 s, inside the 15, however many slots there are. A slot left out is asked
//! first by the next `.live` of that file; its marks stay meanwhile, mapped through the edits.

use crate::kind::kind_of;
use crate::save::parse_changes;
use papote_plugin_sdk::Args;
use serde_json::{Map, Value, json};
use std::collections::{BTreeSet, HashMap};
use std::time::Duration;

/// The editor's slots Files offers, by full id.
pub const EDITOR_SLOTS: [&str; 18] = [
    "files.editor.gutter",
    "files.editor.diagnostics",
    "files.editor.lens",
    "files.editor.changes",
    "files.editor.hover",
    "files.editor.definition",
    "files.editor.type-definition",
    "files.editor.implementation",
    "files.editor.references",
    "files.editor.completion",
    "files.editor.signature",
    "files.editor.rename",
    "files.editor.actions",
    "files.editor.symbols",
    "files.editor.highlights",
    "files.editor.format",
    "files.editor.inlay-hints",
    "files.editor.folding",
];
/// Asked on open and after a save, and live while typing; the others are asked at a place.
pub const PUSHED_SLOTS: [&str; 7] = [
    "files.editor.gutter",
    "files.editor.diagnostics",
    "files.editor.lens",
    "files.editor.changes",
    "files.editor.symbols",
    "files.editor.inlay-hints",
    "files.editor.folding",
];
/// The save chain (decision 26): each contributor gets the previous one's `{ path, text }`.
pub const SAVE_CHAIN: &str = "files.save.transform";

/// The largest text Files passes a contributor (the core takes `args` up to 2 MiB serialized).
pub const TEXT_MAX: usize = 1024 * 1024;
/// `.live` starts no `slot.call` once this has passed since the request (see the module's doc).
pub const START_WITHIN: Duration = Duration::from_secs(4);
/// Files keeps the unsaved text of this many files at most, the least recently sent dropped.
const KEPT_FILES: usize = 8;

/// The core's `slot.call` (`papote:plugin/slots` in the component): the params and the answer as
/// JSON; an error is the call refused whole.
pub trait Slots {
    fn call(&mut self, params: &Value) -> Result<Value, String>;
}

/// A core with no contributor in the workspace: a native test, or before the component's entry
/// sets the host's. A chain answers its `args` unchanged, as the core does when no step ran.
pub struct NoContributors;

impl Slots for NoContributors {
    fn call(&mut self, params: &Value) -> Result<Value, String> {
        Ok(json!({ "results": [], "steps": [], "result": params["args"], "errors": [] }))
    }
}

/// The editor's language for a path, as the widget guesses it (shell/src/editor/languages.ts).
pub fn language_of(path: &str) -> &'static str {
    kind_of(path).language
}

/// The unsaved text of one file, as last sent by the widget.
struct Kept {
    /// The file's root ([`crate::workspace::Workspace::folder`]): a worktree's `a.rs` is not the
    /// main checkout's.
    folder: String,
    path: String,
    base: String,
    rev: u64,
    text: String,
    /// Slots the last `.live` left out for time: asked first next time.
    skipped: Vec<String>,
}

/// What Files holds for the editor's extensions between calls. Lost on a restart: `.live` then
/// answers `resync` and the widget sends the whole text.
#[derive(Default)]
pub struct Extensions {
    kept: Vec<Kept>,
    /// The plugins that answered each slot, to tell the view when they change.
    seen: HashMap<String, BTreeSet<String>>,
    contributors_changed: bool,
}

impl Extensions {
    /// Whether the plugins answering a slot changed since this was last asked (a plugin added
    /// or removed): the view then asks every slot again (`extend.refresh`).
    pub fn take_contributors_changed(&mut self) -> bool {
        std::mem::take(&mut self.contributors_changed)
    }

    /// `editor.extend { path, version, rev, slot, dirty, position?, trigger?, newName?, range?,
    /// only?, options? }`: one slot about the saved
    /// text at `version`. Hover and definition in a dirty buffer ask the live contributors, with
    /// the text at `rev` when Files holds it (the widget sends the typing first), else nothing.
    /// `folder` is the root of `path`.
    pub fn extend(&mut self, slots: &mut dyn Slots, folder: &str, params: &Value) -> Result<Value, String> {
        let args = Args::new(params);
        args.only_for(
            &[
                "path", "version", "rev", "slot", "dirty", "position", "trigger", "newName", "range", "only", "options",
            ],
            "this tool",
        )?;
        let path = args.string("path")?;
        let version = args.string("version")?;
        let rev = rev_of(params)?;
        let slot = args.string("slot")?;
        if !EDITOR_SLOTS.contains(&slot) {
            return Err(format!("{slot} is not a slot Files offers to the editor"));
        }
        let position = position_of(params)?;
        let placed = !PUSHED_SLOTS.contains(&slot);
        let mut given = Map::new();
        given.insert("path".into(), json!(path));
        given.insert("language".into(), json!(language_of(path)));
        given.insert("rev".into(), json!(rev));
        if let Some(p) = position {
            given.insert("position".into(), p);
        }
        if let Some(t) = params.get("trigger") {
            let t = t.as_str().ok_or("trigger must be a string")?;
            given.insert("trigger".into(), json!(t));
        }
        if let Some(n) = params.get("newName") {
            given.insert("newName".into(), json!(n.as_str().ok_or("newName must be a string")?));
        }
        if let Some(only) = params.get("only") {
            let only = only.as_str().filter(|o| ["quickfix", "refactor", "source"].contains(o));
            given.insert("only".into(), json!(only.ok_or("only must be quickfix, refactor or source")?));
        }
        if let Some(r) = params.get("range") {
            let at = |p: &Value| match (p["line"].as_u64(), p["col"].as_u64()) {
                (Some(line), Some(col)) if line >= 1 => Some(json!({ "line": line, "col": col })),
                _ => None,
            };
            let (from, to) = (at(&r["from"]), at(&r["to"]));
            match (from, to) {
                (Some(from), Some(to)) => given.insert("range".into(), json!({ "from": from, "to": to })),
                _ => return Err("range must be { from: { line, col }, to: { line, col } }".into()),
            };
        }
        if let Some(o) = params.get("options") {
            let size = o["tabSize"].as_u64().filter(|n| (1..=64).contains(n));
            match (size, o["insertSpaces"].as_bool()) {
                (Some(tab_size), Some(insert_spaces)) => {
                    given.insert("options".into(), json!({ "tabSize": tab_size, "insertSpaces": insert_spaces }));
                }
                _ => return Err("options must be { tabSize: 1 to 64, insertSpaces: boolean }".into()),
            }
        }
        let live = placed && args.flag("dirty")?;
        if live {
            let Some(kept) = self.kept.iter().find(|k| k.folder == folder && k.path == path && k.rev == rev) else {
                return Ok(json!({ "results": [] }));
            };
            if kept.text.len() > TEXT_MAX {
                return Ok(json!({ "results": [] }));
            }
            given.insert("base".into(), json!(version));
            given.insert("text".into(), json!(kept.text));
        } else {
            given.insert("version".into(), json!(version));
        }
        let mut results = Vec::new();
        self.ask(slots, slot, Value::Object(given), live, &mut results)?;
        Ok(json!({ "results": results }))
    }

    /// `editor.live { path, base, rev, slots, since?, changes?, text? }`: the unsaved text, for
    /// the live contributors of `slots`. `changes` apply to the text kept at rev `since`; with no
    /// such text the answer is `resync: true`. `elapsed` is the time since the request came;
    /// `folder` is the root of `path`.
    pub fn live(&mut self, slots: &mut dyn Slots, folder: &str, params: &Value, elapsed: &dyn Fn() -> Duration) -> Result<Value, String> {
        let args = Args::new(params);
        args.only_for(&["path", "base", "rev", "slots", "since", "changes", "text"], "this tool")?;
        let path = args.string("path")?;
        let base = args.string("base")?;
        let rev = rev_of(params)?;
        let asked: Vec<String> = match params.get("slots") {
            Some(Value::Array(list)) => list
                .iter()
                .filter_map(Value::as_str)
                .filter(|s| PUSHED_SLOTS.contains(s))
                .map(str::to_owned)
                .collect(),
            _ => return Err("slots must be a list of slot ids".into()),
        };
        let Some(at) = self.take_text(folder, path, params)? else {
            return Ok(json!({ "results": [], "resync": true }));
        };
        let mut kept = self.kept.remove(at);
        kept.base = base.to_owned();
        kept.rev = rev;
        // The slots left out last time first, then the others in the widget's order.
        let (mut order, rest): (Vec<String>, Vec<String>) = asked.into_iter().partition(|s| kept.skipped.contains(s));
        order.extend(rest);
        kept.skipped.clear();
        let mut results = Vec::new();
        let mut failure = None;
        if kept.text.len() <= TEXT_MAX {
            let given = json!({ "path": path, "language": language_of(path), "base": kept.base, "rev": rev, "text": kept.text });
            for slot in order {
                if elapsed() >= START_WITHIN || failure.is_some() {
                    kept.skipped.push(slot);
                    continue;
                }
                if let Err(why) = self.ask(slots, &slot, given.clone(), true, &mut results) {
                    failure = Some(why);
                }
            }
        }
        self.kept.push(kept);
        if self.kept.len() > KEPT_FILES {
            self.kept.remove(0);
        }
        match failure {
            Some(why) if results.is_empty() => Err(why),
            _ => Ok(json!({ "results": results })),
        }
    }

    /// Where the text at `rev` is now kept for `path`, after taking `text` or applying `changes`;
    /// `None` when `changes` do not start from the text kept.
    fn take_text(&mut self, folder: &str, path: &str, params: &Value) -> Result<Option<usize>, String> {
        let found = self.kept.iter().position(|k| k.folder == folder && k.path == path);
        if let Some(text) = params.get("text") {
            let text = text.as_str().ok_or("text must be a string")?.to_owned();
            return Ok(Some(match found {
                Some(i) => {
                    self.kept[i].text = text;
                    i
                }
                None => {
                    self.kept.push(Kept {
                        folder: folder.to_owned(),
                        path: path.to_owned(),
                        base: String::new(),
                        rev: 0,
                        text,
                        skipped: Vec::new(),
                    });
                    self.kept.len() - 1
                }
            }));
        }
        let since = params.get("since").and_then(Value::as_u64).ok_or("give text, or since and changes")?;
        let changes = parse_changes(params.get("changes").ok_or("changes are required with since")?)?;
        let Some(i) = found.filter(|&i| self.kept[i].rev == since) else {
            return Ok(None);
        };
        match crate::save::apply(&self.kept[i].text, &changes, "\n") {
            Ok(text) => {
                self.kept[i].text = text;
                Ok(Some(i))
            }
            Err(why) => {
                eprintln!("files: live changes for {path} do not fit the text kept ({why}); asking for it whole");
                self.kept.remove(i);
                Ok(None)
            }
        }
    }

    /// One `slot.call`, its results relayed into `out` as the widget reads them.
    fn ask(&mut self, slots: &mut dyn Slots, slot: &str, args: Value, live: bool, out: &mut Vec<Value>) -> Result<(), String> {
        let mut params = json!({ "slot": slot, "args": args });
        if live {
            params["live"] = json!(true);
        }
        let answer = slots.call(&params).map_err(|why| format!("{slot}: {why}"))?;
        let mut plugins = BTreeSet::new();
        for e in answer["errors"].as_array().into_iter().flatten() {
            let plugin = e["plugin"].as_str().unwrap_or("?");
            plugins.insert(plugin.to_owned());
            eprintln!("files: {plugin} failed on {slot}: {} ({})", e["message"].as_str().unwrap_or(""), e["code"]);
        }
        for r in answer["results"].as_array().into_iter().flatten() {
            let Some(plugin) = r["plugin"].as_str() else { continue };
            plugins.insert(plugin.to_owned());
            match relayed(slot, r) {
                Some(v) => out.push(v),
                None => eprintln!("files: {plugin} answered {slot} without a list of items"),
            }
        }
        // Live calls reach only the live contributors: only a full call says who contributes.
        if !live {
            let before = self.seen.insert(slot.to_owned(), plugins.clone());
            if before.is_some_and(|b| b != plugins) {
                self.contributors_changed = true;
            }
        }
        Ok(())
    }
}

/// One of `slot.call`'s results as `EditorSlotResult` `{ slot, plugin, contribution, priority,
/// rev?, items, incomplete?, activeSignature? }`; `None` when the contributor's answer has no
/// `items` list. `incomplete` (completion: the list is partial, ask again as the word grows) and
/// `activeSignature` (signature help) are relayed as given when they are a bool / a whole number.
fn relayed(slot: &str, r: &Value) -> Option<Value> {
    let answer = &r["result"];
    let items = answer.get("items").filter(|i| i.is_array())?;
    let mut v = json!({
        "slot": slot,
        "plugin": r["plugin"],
        "contribution": r["contribution"].as_str().unwrap_or(""),
        "priority": r["priority"].as_i64().unwrap_or(0),
        "items": items,
    });
    if let Some(rev) = answer.get("rev").and_then(Value::as_u64) {
        v["rev"] = json!(rev);
    }
    if let Some(b) = answer.get("incomplete").and_then(Value::as_bool) {
        v["incomplete"] = json!(b);
    }
    if let Some(n) = answer.get("activeSignature").and_then(Value::as_u64) {
        v["activeSignature"] = json!(n);
    }
    if let Some(b) = answer.get("partial").and_then(Value::as_bool) {
        v["partial"] = json!(b);
    }
    Some(v)
}

fn rev_of(params: &Value) -> Result<u64, String> {
    params.get("rev").and_then(Value::as_u64).ok_or_else(|| "rev must be a whole number".into())
}

/// `position { line, col }`, when given.
fn position_of(params: &Value) -> Result<Option<Value>, String> {
    let Some(p) = params.get("position") else { return Ok(None) };
    match (p["line"].as_u64(), p["col"].as_u64()) {
        (Some(line), Some(col)) if line >= 1 => Ok(Some(json!({ "line": line, "col": col }))),
        _ => Err("position must be { line, col }".into()),
    }
}

/// The save chain over the editor's `text` of `path`: the text the last contributor gave, `None`
/// when it is unchanged (or the text is too large to pass), or why the save must not be written
/// (a contributor failed, which stops the chain, or the call was refused).
pub fn transform(slots: &mut dyn Slots, path: &str, text: &str) -> Result<Option<String>, String> {
    if text.len() > TEXT_MAX {
        eprintln!("files: {path} is over {TEXT_MAX} bytes: saved without the save chain");
        return Ok(None);
    }
    let params = json!({ "slot": SAVE_CHAIN, "args": { "path": path, "language": language_of(path), "text": text } });
    let answer = slots.call(&params).map_err(|why| format!("the save chain could not run: {why}"))?;
    if let Some(e) = answer["errors"].as_array().and_then(|list| list.first()) {
        let plugin = e["plugin"].as_str().unwrap_or("a plugin");
        return Err(format!(
            "{plugin} failed in the save chain: {}",
            e["message"].as_str().unwrap_or("no reason given")
        ));
    }
    match answer["result"]["text"].as_str() {
        Some(out) if out != text => Ok(Some(out.to_owned())),
        Some(_) => Ok(None),
        None => Err("the save chain answered no text".into()),
    }
}
