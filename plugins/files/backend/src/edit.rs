//! `edit` and `write` (wiki: Files plugin › files.edit, files.write, Two agents on one file).
//!
//! Decision 16: an edit by `lines` and a write over an existing file must send the version the
//! agent last read; when the content changed since, nothing is written.
//!
//! STOPGAP (slice F1, b): a tool call carries no conversation or step yet (piece 1), so the
//! refusal says "changed since your read" without "at step <n>, by <conversation title>", and
//! Files does not record who made each write.
//!
//! Decision 13: an edit or a write over a file the person has unsaved edits in is not written.
//! Each is first a [`Planned`] write; the caller ([`crate::plugin`]) commits it, or holds it as a
//! proposal ([`crate::proposals`]) when the Files tab says the file is dirty.

use crate::actions::check_name;
use crate::doc::{Doc, in_eol, line_span, parse_range, range_text};
use crate::limits::Limits;
use crate::trash::{Trash, Undos};
use crate::workspace::{Workspace, create_atomic, human_size, io_error, is_binary, refuse_git, version_of, write_atomic};
use papote_plugin_sdk::Args;
use serde_json::{Value, json};
use std::path::PathBuf;

/// A write worked out but not done: the file's bytes now and after, and the answer without the
/// new version.
#[derive(Debug)]
pub struct Planned {
    pub rel: String,
    pub abs: PathBuf,
    /// The file's bytes now; none for a file that does not exist yet.
    pub before: Vec<u8>,
    pub after: Vec<u8>,
    /// The file does not exist: committing creates it (and its folder), never over a file that
    /// appeared since.
    pub create: bool,
    pub answer: Value,
}

impl Planned {
    /// Writes it; the answer gets the new version, and `created: true` for a new file.
    pub fn commit(self) -> Result<Value, String> {
        let rel = &self.rel;
        if self.create {
            if let Some(parent) = self.abs.parent() {
                std::fs::create_dir_all(parent).map_err(|e| io_error(rel, &e))?;
            }
            // Never over a file that appeared since the agent looked, and never half written.
            create_atomic(&self.abs, &self.after).map_err(|e| match e.kind() {
                std::io::ErrorKind::AlreadyExists => format!("{rel} exists now: it appeared since you looked; nothing was changed: read it first"),
                _ => io_error(rel, &e),
            })?;
        } else {
            // Another writer (a shell, a formatter) may have changed the file since it was read:
            // checked again just before the write, as a save is; a window of one read is left.
            let now = std::fs::read(&self.abs).map_err(|e| io_error(rel, &e))?;
            if now != self.before {
                return Err(stale(rel));
            }
            write_atomic(&self.abs, &self.after).map_err(|e| io_error(rel, &e))?;
        }
        let mut answer = self.answer;
        answer["version"] = json!(version_of(&self.after));
        if self.create {
            answer["created"] = json!(true);
        }
        Ok(answer)
    }
}

/// What becomes of a planned write: written ([`Planned::commit`]), or held as a proposal.
pub type Decide<'a> = &'a mut dyn FnMut(Planned) -> Result<Value, String>;

/// How a refused `edit` or `write` ends.
const NOTHING_CHANGED: &str = "nothing was changed";

/// The refusal of decision 16, without the step and title (STOPGAP b).
pub fn stale(rel: &str) -> String {
    format!("{rel} changed since your read; nothing was changed: read it again")
}

/// `edit`: replaces `old` (found exactly once) or the lines `lines` by `new`; `decide` writes it
/// or holds it.
pub fn edit(ws: &Workspace, limits: &Limits, args: &Args, decide: Decide) -> Result<Value, String> {
    args.only_for(&["path", "old", "new", "lines", "version"], "this tool")?;
    let t = ws.resolve(args.string("path")?)?;
    refuse_git(&t.rel)?;
    ws.refuse_links(&t.rel, true, NOTHING_CHANGED)?;
    let rel = t.rel.as_str();
    let new = args.string("new")?;
    let old = args.opt_string("old")?;
    let lines = args.opt_string("lines")?;
    let version = args.opt_string("version")?;
    if old.is_some() == lines.is_some() {
        return Err("give old (the exact text to replace) or lines (\"16-17\"), not both and not neither; nothing was changed".into());
    }
    let meta = std::fs::metadata(&t.abs).map_err(|e| format!("{} (files.edit changes an existing file; files.write creates one)", io_error(rel, &e)))?;
    if meta.is_dir() {
        return Err(format!("{rel} is a folder; nothing was changed"));
    }
    if meta.len() > limits.max_open_bytes() {
        return Err(format!(
            "{rel} is {}, over maxOpenMB {}: Files does not edit a file that large; nothing was changed",
            human_size(meta.len()),
            limits.max_open_mb
        ));
    }
    let bytes = std::fs::read(&t.abs).map_err(|e| io_error(rel, &e))?;
    if is_binary(&bytes) {
        return Err(format!("{rel} is a binary file: Files does not edit it; nothing was changed"));
    }
    let now = version_of(&bytes);
    let mut doc = Doc::parse(&bytes).map_err(|e| format!("{rel}: {e}"))?;
    let change = match (old, lines) {
        (Some(old), _) => by_text(&mut doc, old, new)?,
        (None, Some(range)) => {
            match version {
                None => {
                    return Err(format!(
                        "an edit by lines needs the version of your last files.read or files.search of {rel}; nothing was changed: read it again"
                    ));
                }
                Some(v) if v != now => return Err(stale(rel)),
                Some(_) => {}
            }
            by_lines(&mut doc, range, new)?
        }
        (None, None) => unreachable!("checked above"),
    };
    let answer = json!({
        "path": rel,
        "replaced": change.replaced,
        "now": change.now,
        "added": change.added,
        "removed": change.removed,
    });
    decide(Planned {
        rel: rel.to_owned(),
        abs: t.abs.clone(),
        before: bytes,
        after: doc.to_bytes(),
        create: false,
        answer,
    })
}

struct Change {
    replaced: String,
    /// The lines of the new text, none when it was empty (a deletion).
    now: Option<String>,
    added: usize,
    removed: usize,
}

fn line_at(text: &str, pos: usize) -> usize {
    text[..pos].matches('\n').count() + 1
}

fn by_text(doc: &mut Doc, old: &str, new: &str) -> Result<Change, String> {
    if old.is_empty() {
        return Err("old is empty: give the exact text to replace; nothing was changed".into());
    }
    let mut old = old.to_owned();
    let mut new = new.to_owned();
    let mut found: Vec<usize> = doc.text.match_indices(&old).map(|(i, _)| i).collect();
    if found.is_empty() && doc.eol() == "\r\n" && old.contains('\n') {
        // The agent writes `\n`; the file has `\r\n`.
        old = in_eol(&old, "\r\n");
        new = in_eol(&new, "\r\n");
        found = doc.text.match_indices(&old).map(|(i, _)| i).collect();
    }
    match found.len() {
        0 => return Err("text not found; nothing was changed".into()),
        1 => {}
        n => {
            let at: Vec<String> = found.iter().take(10).map(|&p| line_at(&doc.text, p).to_string()).collect();
            let list = match at.split_last() {
                Some((last, rest)) if !rest.is_empty() => format!("{} and {last}", rest.join(", ")),
                _ => at.join(""),
            };
            return Err(format!(
                "The text to replace appears {n} times (lines {list}). Nothing was changed: give more context, or a line range."
            ));
        }
    }
    let pos = found[0];
    let start = line_at(&doc.text, pos);
    // The new lines take the ending of the lines they go in, so a CRLF file stays CRLF.
    let new = in_eol(&new, eol_at(&doc.text, pos, &old, doc.eol()));
    doc.text.replace_range(pos..pos + old.len(), &new);
    let (removed, added) = (line_span(&old).max(1), line_span(&new));
    Ok(Change {
        replaced: range_text(start, start + removed - 1),
        now: (added > 0).then(|| range_text(start, start + added - 1)),
        added,
        removed,
    })
}

/// The line ending of the text `old` replaces at `pos`: its own when it holds one, else the one
/// ending the line it sits in; for the file's last line, which has none, the file's usual one.
fn eol_at(text: &str, pos: usize, old: &str, usual: &'static str) -> &'static str {
    if old.contains("\r\n") {
        return "\r\n";
    }
    if old.contains('\n') {
        return "\n";
    }
    match text[pos..].find('\n') {
        Some(i) if text[..pos + i].ends_with('\r') => "\r\n",
        Some(_) => "\n",
        None => usual,
    }
}

fn by_lines(doc: &mut Doc, range: &str, new: &str) -> Result<Change, String> {
    let (from, to) = parse_range(range)?;
    let eol = doc.eol();
    // Where the lines `from` to `to` sit in the text, and the ending of line `to`: the lines are
    // walked, never listed (a file of empty lines has as many as it has bytes).
    let (mut n, mut start, mut end) = (0, 0, 0);
    let mut last_end = None;
    for (body, ending) in doc.lines() {
        n += 1;
        if n == from {
            start = end;
        }
        end += body.len() + ending.len();
        if n == to {
            last_end = Some(ending);
            break;
        }
    }
    let Some(last_end) = last_end else {
        return Err(format!("range outside the file: it has {n} lines; nothing was changed"));
    };
    let mut text = String::new();
    let added = if new.is_empty() {
        0
    } else {
        let new = in_eol(new, eol);
        let body = new.strip_suffix(eol).unwrap_or(&new);
        text.push_str(body);
        // The last line replaced keeps its ending; the file's last line, which has none, takes
        // the one the new text ends with, so an edit can add the final line break.
        text.push_str(match last_end {
            "" if new.ends_with(eol) => eol,
            ending => ending,
        });
        body.matches('\n').count() + 1
    };
    // The lines before and after stay as they are, byte for byte.
    doc.text.replace_range(start..end, &text);
    Ok(Change {
        replaced: range_text(from, to),
        now: (added > 0).then(|| range_text(from, from + added - 1)),
        added,
        removed: to - from + 1,
    })
}

/// `delete`: moves one file, never a folder, to the system trash (decision 8), through the host's
/// `papote:trash`, which keeps an undo copy (decision 28): the token is remembered in `undos`, for
/// the Files tab's Undo. With `version`, only when the file is still as read. Never deleted for
/// good: when the host cannot trash, nothing is deleted and the answer says why.
///
/// The folders on the way must be real folders, never links, so a path cannot slip out of the
/// workspace; a link at the end is trashed itself, never what it points to. A file the Files tab
/// has unsaved edits in (`is_dirty`) is not deleted. Git is not asked: the usual case is a file
/// the agent just made, and no other Files tool looks at Git either. Answers
/// `{ path, deleted, trash, undo, link, size }` and, for the caller, the token (`None`: no undo).
pub fn delete(
    ws: &Workspace,
    args: &Args,
    is_dirty: impl Fn(&str) -> bool,
    trash: &mut dyn Trash,
    undos: &mut Undos,
) -> Result<(Value, Option<String>), String> {
    args.only_for(&["path", "version"], "this tool")?;
    let t = ws.resolve(args.string("path")?)?;
    refuse_git(&t.rel)?;
    let rel = t.rel.as_str();
    if rel.is_empty() {
        return Err("path names the workspace folder: give a file; nothing was deleted".into());
    }
    let version = args.opt_string("version")?;
    ws.refuse_links(rel, false, "nothing was deleted")?;
    let link = std::fs::symlink_metadata(&t.abs).map_err(|e| io_error(rel, &e))?;
    let is_link = link.file_type().is_symlink();
    if link.is_dir() || (is_link && std::fs::metadata(&t.abs).is_ok_and(|m| m.is_dir())) {
        return Err(format!("{rel} is a folder: files.delete removes one file only; nothing was deleted"));
    }
    if is_dirty(rel) {
        return Err(format!("{rel} has unsaved edits in the Files tab; nothing was deleted"));
    }
    if let (Some(v), false) = (&version, is_link) {
        let bytes = std::fs::read(&t.abs).map_err(|e| io_error(rel, &e))?;
        if &version_of(&bytes) != v {
            return Err(stale(rel));
        }
    }
    let size = link.len();
    // The workspace is `/workspace` in the component: the path the host takes.
    let guest = t.abs.to_string_lossy().replace('\\', "/");
    let token = trash.trash(&guest)?;
    if let Some(token) = &token {
        undos.remember(token.clone(), rel.to_owned(), false);
    }
    let answer = json!({ "path": rel, "deleted": true, "trash": true, "undo": token.is_some(), "link": is_link, "size": human_size(size) });
    Ok((answer, token))
}

/// What a write puts over an existing file: the file's BOM and line ending are kept when the agent
/// sends plain `\n` text.
fn rewritten(content: &str, old: &[u8]) -> Vec<u8> {
    let Ok(doc) = Doc::parse(old) else {
        return content.as_bytes().to_vec();
    };
    let text = if content.contains("\r\n") {
        content.to_owned()
    } else {
        in_eol(content, doc.eol())
    };
    Doc { bom: doc.bom, text }.to_bytes()
}

/// `write`: creates a file (and its folder), or replaces an existing one's whole content, which
/// `decide` writes or holds. As `edit` does, it refuses a binary file and one over `maxOpenMB`.
pub fn write(ws: &Workspace, limits: &Limits, args: &Args, decide: Decide) -> Result<Value, String> {
    args.only_for(&["path", "content", "version"], "this tool")?;
    let t = ws.resolve(args.string("path")?)?;
    refuse_git(&t.rel)?;
    let rel = t.rel.as_str();
    if rel.is_empty() {
        return Err("path names the workspace folder: give a file".into());
    }
    // A write that does not replace a file creates one: the names the Explorer refuses are
    // refused here too (`nul.txt` is a device and `notes:x` a stream on Windows, whatever the stat says).
    if !std::fs::symlink_metadata(&t.abs).is_ok_and(|m| m.is_file()) {
        check_name(rel).map_err(|e| format!("{e}; nothing was changed"))?;
    }
    ws.refuse_links(rel, true, NOTHING_CHANGED)?;
    let content = args.string("content")?.to_owned();
    let version = args.opt_string("version")?;
    let mut answer = json!({ "path": rel, "lines": line_span(&content) });
    match std::fs::metadata(&t.abs) {
        Ok(m) if m.is_dir() => Err(format!("{rel} is a folder; nothing was changed")),
        Ok(m) => {
            let Some(version) = version else {
                return Err(format!(
                    "{rel} exists: a write over an existing file needs the version of your last files.read of it; nothing was changed: read it again"
                ));
            };
            if m.len() > limits.max_open_bytes() {
                return Err(format!(
                    "{rel} is {}, over maxOpenMB {}: Files does not replace a file that large; nothing was changed",
                    human_size(m.len()),
                    limits.max_open_mb
                ));
            }
            let bytes = std::fs::read(&t.abs).map_err(|e| io_error(rel, &e))?;
            if is_binary(&bytes) {
                return Err(format!("{rel} is a binary file: Files does not replace it; nothing was changed"));
            }
            if version_of(&bytes) != version {
                return Err(stale(rel));
            }
            let out = rewritten(&content, &bytes);
            answer["replaced"] = json!(true);
            decide(Planned {
                rel: rel.to_owned(),
                abs: t.abs.clone(),
                before: bytes,
                after: out,
                create: false,
                answer,
            })
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            if version.is_some() {
                return Err(format!(
                    "{rel} no longer exists: it was deleted since your read; nothing was changed. Write it without a version to create it"
                ));
            }
            // A file the Files tab holds unsaved edits for is held as a proposal, not created.
            decide(Planned {
                rel: rel.to_owned(),
                abs: t.abs.clone(),
                before: Vec::new(),
                after: content.into_bytes(),
                create: true,
                answer,
            })
        }
        Err(e) => Err(io_error(rel, &e)),
    }
}
