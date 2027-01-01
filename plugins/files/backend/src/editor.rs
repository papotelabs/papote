//! The handlers `ui-code-editor` calls for the Files tab (wiki: Code editor widget, the
//! contract in packages/plugin/src/editor.ts): `editor.open` and `editor.read` in parts; the save
//! is `editor.save` ([`crate::save`]). A UTF-8 text file within `maxOpenMB` opens for editing; a
//! larger one, or one in another encoding, opens `readOnly`.
//!
//! The text goes as the editor counts it: lines joined by `\n` (a `\r\n` ending is told as `eol`,
//! not sent), `"a\n"` being two lines; a UTF-8 BOM is left out; a file that is not UTF-8 is read
//! as Latin-1, a guess, as `read` does. The version is the same hash as the agent's tools give, kept
//! with the file's line offsets between calls ([`crate::index`]), so a `read` or a `find` on a
//! large file reads only what it needs.

use crate::bases::Bases;
use crate::index::{self, Stamp};
use crate::limits::{Limits, OnDiskChange};
use crate::textdiff;
use crate::workspace::{LINE_MAX, Unit, Workspace, clip, head, io_error, is_binary, line_text, opt_usize, read_line};
use papote_plugin_sdk::Args;
use serde_json::{Value, json};
use std::io::BufRead;
use std::path::Path;

/// `open` sends the text itself up to this size (the contract's 512 KiB); a larger file is read
/// in parts.
pub const INLINE_BYTES: u64 = 512 * 1024;

/// The text of one `read` part at most (the contract's 1 MiB), but always one line.
pub const PART_BYTES: usize = 1024 * 1024;

const BOM: &[u8] = b"\xef\xbb\xbf";

/// What a scan of a text file found.
struct Scanned {
    version: String,
    /// Lines as the editor counts them.
    lines: usize,
    eol: &'static str,
    latin1: bool,
    /// Whether a line's text is over [`PART_BYTES`], so that `read` cuts it ([`long_line`]).
    long: bool,
    /// The whole text, when it was asked for.
    text: Option<String>,
}

/// One line's text, the BOM left out of the first.
fn text_of(n: usize, raw: &[u8]) -> (String, bool) {
    let raw = if n == 1 { raw.strip_prefix(BOM).unwrap_or(raw) } else { raw };
    line_text(raw)
}

/// The length of [`text_of`]'s text, the text not built.
fn text_len(n: usize, raw: &[u8]) -> usize {
    let raw = if n == 1 { raw.strip_prefix(BOM).unwrap_or(raw) } else { raw };
    let raw = raw.strip_suffix(b"\n").unwrap_or(raw);
    let raw = raw.strip_suffix(b"\r").unwrap_or(raw);
    match std::str::from_utf8(raw) {
        Ok(_) => raw.len(),
        // Read as Latin-1, a byte that is not ASCII is two bytes of text.
        Err(_) => raw.len() + raw.iter().filter(|b| !b.is_ascii()).count(),
    }
}

/// The first line (from 1) of a file's `bytes` whose text, as the editor holds it, is over
/// [`PART_BYTES`]: the line `read` cuts ([`Taken::push`]). The editor then holds less than the
/// file, and offsets in its text are not offsets in the file's: such a file opens read-only
/// (`open`), is never merged into a buffer (`changes`) and is never saved ([`crate::save`]). A
/// file sent inline has none: a line of over 1 MiB of text is over 512 KiB of file, even read as
/// Latin-1.
pub fn long_line(bytes: &[u8]) -> Option<usize> {
    let mut lines = bytes.split_inclusive(|&b| b == b'\n').enumerate();
    lines.find(|&(i, raw)| text_len(i + 1, raw) > PART_BYTES).map(|(i, _)| i + 1)
}

/// [`long_line`] of a text as the editor holds it (`\n` line ends, no BOM left out).
pub fn long_line_in(text: &str) -> Option<usize> {
    text.split('\n').position(|line| line.len() > PART_BYTES).map(|i| i + 1)
}

fn scan_text(path: &Path, keep_text: bool) -> std::io::Result<Scanned> {
    let mut text = keep_text.then(String::new);
    let mut eol = None;
    let mut latin1 = false;
    let mut long = false;
    // A scan through the index keeps the version and the line offsets for later `read`s.
    // The editor holds a file it opens whole (under `maxOpenMB`): its lines are never cut.
    let cap = if keep_text { usize::MAX } else { LINE_MAX };
    let found = index::scan(path, cap, |n, raw| {
        let (line, utf8) = text_of(n, raw);
        latin1 |= !utf8;
        long |= line.len() > PART_BYTES;
        let ended = raw.ends_with(b"\n");
        if ended && eol.is_none() {
            eol = Some(if raw.ends_with(b"\r\n") { "\r\n" } else { "\n" });
        }
        if let Some(t) = text.as_mut() {
            t.push_str(&line);
            if ended {
                t.push('\n');
            }
        }
        true
    })?;
    Ok(Scanned {
        version: found.version.clone(),
        lines: found.lines(),
        eol: eol.unwrap_or("\n"),
        latin1,
        long,
        text,
    })
}

/// `editor.open { path }`: `{ binary: true }`, or the version, the line count, the line ending
/// and the encoding, with the text when the file is small. Over `maxOpenMB` the mode is `window`,
/// which the widget shows as too large (the tab does not open such a file: `file.info` says so).
/// `readOnly` unless it is UTF-8 text in buffer mode: only that is saved. `readOnly` too, with
/// `readOnlyReason: "long-line"`, for a file read in parts that has a line `read` cuts
/// ([`long_line`]): the editor then holds less than the file.
pub fn open(ws: &Workspace, limits: &Limits, bases: &Bases, params: &Value) -> Result<Value, String> {
    let args = Args::new(params);
    args.only_for(&["path"], "this tool")?;
    let t = ws.resolve(args.string("path")?)?;
    let rel = t.rel.as_str();
    let meta = std::fs::metadata(&t.abs).map_err(|e| io_error(rel, &e))?;
    if meta.is_dir() {
        return Err(format!("{rel} is a folder"));
    }
    if is_binary(&head(&t.abs).map_err(|e| io_error(rel, &e))?) {
        return Ok(json!({ "binary": true }));
    }
    let size = meta.len();
    let window = size > limits.max_open_bytes();
    // The whole text of a file the editor holds whole: kept as the base `changes` starts from.
    let s = scan_text(&t.abs, !window).map_err(|e| io_error(rel, &e))?;
    let mut answer = json!({
        "version": s.version,
        "size": size,
        "lines": s.lines,
        "eol": s.eol,
        "encoding": if s.latin1 { "latin-1" } else { "utf-8" },
        "mode": if window { "window" } else { "buffer" },
        "readOnly": window || s.latin1,
    });
    if let Some(text) = s.text {
        bases.keep(&s.version, &text);
        if size <= INLINE_BYTES {
            answer["text"] = json!(text);
        } else if s.long {
            answer["readOnly"] = json!(true);
            answer["readOnlyReason"] = json!("long-line");
        }
    }
    Ok(answer)
}

/// `editor.version { path }`: the file's version now, `{ version }`, or `{ gone: true }`. The Files
/// tab asks it every few seconds for the file it shows (its stand-in for a watcher, which Papote
/// does not give a plugin yet): cheap while the file's size and modification time hold
/// ([`crate::index`]).
pub fn version(ws: &Workspace, params: &Value) -> Result<Value, String> {
    let args = Args::new(params);
    args.only_for(&["path"], "this tool")?;
    let t = ws.resolve(args.string("path")?)?;
    match std::fs::metadata(&t.abs) {
        Ok(m) if m.is_file() => Ok(json!({ "version": index::index(&t.abs).map_err(|e| io_error(&t.rel, &e))?.version })),
        Ok(_) => Ok(json!({ "gone": true })),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(json!({ "gone": true })),
        Err(e) => Err(io_error(&t.rel, &e)),
    }
}

/// `editor.recreate { path, base }`: writes back a file deleted or moved on disk while its editor
/// held unsaved edits, as it was at `base` (the version the editor started from), so that the
/// editor's own save of those edits then finds its base and writes them. The bytes are the kept
/// text of `base` ([`Bases`]) as the file had them: `\n` or `\r\n` endings, with or without a BOM,
/// whichever gives `base` again. Never over an entry (`{ exists: true }` then: the save goes to the
/// file there); refused when the base's text is not kept or was a file with mixed endings.
pub fn recreate(ws: &Workspace, bases: &Bases, params: &Value) -> Result<Value, String> {
    let args = Args::new(params);
    args.only_for(&["path", "base"], "this tool")?;
    let t = ws.resolve(args.string("path")?)?;
    let rel = t.rel.as_str();
    let base = args.string("base")?;
    // The name is the one the file had: not judged as a new one (`aux.c` is a file on Linux), but
    // Git's own folder and links stay refused, as `resolve` refuses a path outside the workspace.
    crate::workspace::refuse_git(rel)?;
    ws.refuse_links(rel, false, "nothing was written")?;
    if std::fs::symlink_metadata(&t.abs).is_ok() {
        return Ok(json!({ "exists": true }));
    }
    let text = bases
        .get(base)
        .ok_or_else(|| format!("{rel}: its text as last opened is no longer kept; copy your text into a new file"))?;
    let crlf = text.replace('\n', "\r\n");
    let bytes = [text.as_bytes(), crlf.as_bytes()]
        .into_iter()
        .flat_map(|b| [b.to_vec(), [BOM, b].concat()])
        .find(|b| crate::workspace::version_of(b) == base)
        .ok_or_else(|| format!("{rel}: its text as last opened cannot be rebuilt byte for byte; copy your text into a new file"))?;
    if let Some(parent) = t.abs.parent() {
        std::fs::create_dir_all(parent).map_err(|e| io_error(rel, &e))?;
    }
    match crate::workspace::create_atomic(&t.abs, &bytes) {
        Ok(()) => Ok(json!({ "version": base })),
        Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => Ok(json!({ "exists": true })),
        Err(e) => Err(io_error(rel, &e)),
    }
}

/// The text as the editor holds it, from the file's bytes: the BOM left out, each line's `\r\n`
/// or `\n` read as `\n`, a line that is not UTF-8 read as Latin-1 (as `open` and `read` give it).
pub fn editor_text(bytes: &[u8]) -> String {
    let mut text = String::with_capacity(bytes.len());
    for (i, raw) in bytes.split_inclusive(|&b| b == b'\n').enumerate() {
        text.push_str(&text_of(i + 1, raw).0);
        if raw.ends_with(b"\n") {
            text.push('\n');
        }
    }
    text
}

/// `editor.changes { path, base }` (the widget's `rebase`): `{ version, changes }` that turn the
/// text of `base` into the file's text now, or `{ version, reload: true }` when Files cannot say
/// (the base's text is not kept, the file is over `maxOpenMB` or binary now, or the diff is too
/// large), or when `onDiskChange` is `ask`: the widget then reloads a clean buffer silently and
/// says `conflict` for a dirty one (Compare / Keep mine / Take theirs) instead of merging. The
/// disk's text is kept in turn, as the next base.
pub fn changes(ws: &Workspace, limits: &Limits, bases: &Bases, params: &Value) -> Result<Value, String> {
    let args = Args::new(params);
    args.only_for(&["path", "base"], "this tool")?;
    let t = ws.resolve(args.string("path")?)?;
    let rel = t.rel.as_str();
    let base = args.string("base")?;
    let meta = std::fs::metadata(&t.abs).map_err(|e| io_error(rel, &e))?;
    if meta.is_dir() {
        return Err(format!("{rel} is a folder"));
    }
    // A file over `maxOpenMB` is never read whole into memory: the version comes from the kept index.
    if meta.len() > limits.max_open_bytes() {
        let version = index::index(&t.abs).map_err(|e| io_error(rel, &e))?.version.clone();
        return Ok(if version == base {
            json!({ "version": version, "changes": [] })
        } else {
            json!({ "version": version, "reload": true })
        });
    }
    let bytes = std::fs::read(&t.abs).map_err(|e| io_error(rel, &e))?;
    let version = crate::workspace::version_of(&bytes);
    if version == base {
        return Ok(json!({ "version": version, "changes": [] }));
    }
    let reload = json!({ "version": version, "reload": true });
    if is_binary(&bytes) {
        return Ok(reload);
    }
    let now = editor_text(&bytes);
    bases.keep(&version, &now);
    if limits.on_disk_change == OnDiskChange::Ask {
        return Ok(reload);
    }
    let Some(before) = bases.get(base) else { return Ok(reload) };
    // A text with a line `read` cuts is not the one the editor holds, so offsets in it are not
    // offsets in the buffer; and a file that has such a line now is one to open again, read-only.
    if long_line_in(&before).is_some() || long_line_in(&now).is_some() {
        return Ok(reload);
    }
    match textdiff::changes(&before, &now) {
        Some(changes) => {
            let list: Vec<Value> = changes.iter().map(|c| json!({ "from": c.from, "to": c.to, "insert": c.insert })).collect();
            Ok(json!({ "version": version, "changes": list }))
        }
        None => Ok(reload),
    }
}

/// A part of a file's text: lines `from` to `to`, joined by `\n`.
#[derive(Debug)]
pub struct Part {
    pub version: String,
    pub from: usize,
    pub to: usize,
    pub text: String,
    /// Line `from`, when it alone passed the cap and only its start is in `text`.
    pub cut: Option<usize>,
}

/// Lines `from..=to` (as the editor counts them), stopping before `cap` bytes of text but
/// holding line `from`, cut to `cap` (and named in `cut`) when it alone passes it, so a minified
/// file's one line is never answered whole. Fails when `from` is past the end. The version and
/// where the lines start come from the file's kept index ([`crate::index`]) while its size and
/// modification time are unchanged, so only the part is read.
pub fn read_part(path: &Path, from: usize, to: usize, cap: usize) -> std::io::Result<Part> {
    let found = index::index(path)?;
    let lines = found.lines();
    if from > lines {
        return Err(std::io::Error::other(format!("line {from} is past the end: the file has {lines} lines")));
    }
    let (n, mut reader) = index::reader_at(path, &found, from)?;
    let mut taken = take_lines(&mut reader, n, from, to, cap)?;
    // The empty line after a final line break is not one a read sees.
    if !taken.full && found.ended && to >= lines && taken.last + 1 == lines {
        if taken.last >= from {
            taken.text.push('\n');
        }
        taken.last = lines;
    }
    Ok(Part {
        version: version_read(path, &found)?,
        from,
        to: taken.last,
        text: taken.text,
        cut: taken.cut,
    })
}

/// The lines of a part, taken one after another from line `from` ([`Taken::push`]): its text, the
/// last line in it, whether it stopped because the next line would pass the cap, and the line cut
/// to the cap if any. `read_part` fills one from a file, [`crate::kept_text`] from a text it holds.
pub struct Taken {
    from: usize,
    pub text: String,
    pub last: usize,
    pub full: bool,
    pub cut: Option<usize>,
}

impl Taken {
    /// No line yet of a part that starts at line `from`.
    pub fn new(from: usize) -> Self {
        Taken {
            from,
            text: String::new(),
            last: from - 1,
            full: false,
            cut: None,
        }
    }

    /// Adds line `n`, the one after `last`. False, the part being `full`, when it would pass `cap`
    /// bytes of text. Line `from` is always taken: cut to `cap` at a character boundary, and named
    /// in `cut`, when it alone passes it.
    pub fn push(&mut self, n: usize, line: &str, cap: usize) -> bool {
        if n > self.from && self.text.len() + 1 + line.len() > cap {
            self.full = true;
            return false;
        }
        if n > self.from {
            self.text.push('\n');
        }
        if line.len() > cap {
            self.cut = Some(n);
            self.text.push_str(&clip(line, cap, Unit::Bytes));
        } else {
            self.text.push_str(line);
        }
        self.last = n;
        true
    }
}

/// Reads lines `n..=to` (the reader being at line `n`) into a [`Taken`], keeping those from `from` on.
fn take_lines(reader: &mut impl BufRead, mut n: usize, from: usize, to: usize, cap: usize) -> std::io::Result<Taken> {
    let mut taken = Taken::new(from);
    let mut raw = Vec::new();
    while n <= to {
        // Read past `cap` by a character at most, after the BOM the text leaves out and before a
        // character the cut drops: enough to know the cap is passed, and to cut there.
        if n < from || read_line(reader, &mut raw, cap.saturating_add(BOM.len() + 4), |_| {})?.0 == 0 {
            break;
        }
        let (line, _) = text_of(n, &raw);
        if !taken.push(n, &line, cap) {
            break;
        }
        n += 1;
    }
    Ok(taken)
}

/// The version of the file as it was read. Changed while it was read: the version is the file's
/// now, which the caller compares.
fn version_read(path: &Path, found: &index::Index) -> std::io::Result<String> {
    if Stamp::of(path)? == found.stamp {
        return Ok(found.version.clone());
    }
    Ok(index::index(path)?.version.clone())
}

/// `editor.read { path, version, from, to }`: a part of at most 1 MiB, refused when the file no
/// longer has `version` (the widget then opens it again).
pub fn read(ws: &Workspace, params: &Value) -> Result<Value, String> {
    let args = Args::new(params);
    args.only_for(&["path", "version", "from", "to"], "this tool")?;
    let t = ws.resolve(args.string("path")?)?;
    let rel = t.rel.as_str();
    let version = args.string("version")?;
    let from = opt_usize(&args, "from", 1)?.ok_or("from is required")?;
    let to = opt_usize(&args, "to", 1)?.ok_or("to is required")?;
    if to < from {
        return Err(format!("from {from} is after to {to}"));
    }
    if is_binary(&head(&t.abs).map_err(|e| io_error(rel, &e))?) {
        return Err(format!("changed: {rel} is binary now"));
    }
    let part = read_part(&t.abs, from, to, PART_BYTES).map_err(|e| io_error(rel, &e))?;
    if part.version != version {
        return Err(format!("changed: {rel} changed since it was opened"));
    }
    let mut answer = json!({ "version": part.version, "from": part.from, "to": part.to, "text": part.text });
    if let Some(n) = part.cut {
        answer["cut"] = json!(n);
    }
    Ok(answer)
}
