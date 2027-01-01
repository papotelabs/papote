//! The workspace folder as Files sees it: paths the agent gives, resolved inside it; a file's
//! version (decision 16); binary detection (decision 6); text decoding; sizes for people.
//!
//! In the component the folder is the pre-open `/workspace` (wiki: Plugin sandbox › Names
//! inside the component); in the tests it is a temp folder. The sandbox already stops any
//! reach outside it: the checks here only give the agent a clear error.

use std::fs::File;
use std::io::{BufRead, BufReader, Read};
use std::path::{Path, PathBuf};

/// Bytes looked at for a NUL (decision 6, as Git does).
pub const BINARY_PROBE: usize = 8 * 1024;

/// The folder Files works in: the workspace folder, or a folder inside it such as a worktree
/// ([`Workspace::within`], `root.rs`).
#[derive(Debug, Clone)]
pub struct Workspace {
    pub root: PathBuf,
    /// The root's path from the workspace folder, `/`-separated; empty for the workspace folder.
    /// What Files keeps by path is keyed by it with the path.
    pub folder: String,
}

/// A path the agent gave, resolved.
#[derive(Debug, Clone)]
pub struct Target {
    /// Relative to the workspace, with `/`; empty for the folder itself.
    pub rel: String,
    /// Where it is (inside `root`).
    pub abs: PathBuf,
}

impl Workspace {
    pub fn new(root: impl Into<PathBuf>) -> Workspace {
        Workspace {
            root: root.into(),
            folder: String::new(),
        }
    }

    /// The folder must be there (decision 7: the core owns this state; Files only says so).
    pub fn check(&self) -> Result<(), String> {
        if self.root.is_dir() {
            Ok(())
        } else {
            Err("workspace folder missing: nothing was read or changed".into())
        }
    }

    /// Resolves `path`, relative to the workspace. An absolute path or one that climbs out is
    /// refused: Files reaches only the workspace folder.
    pub fn resolve(&self, path: &str) -> Result<Target, String> {
        self.check()?;
        let p = path.trim().replace('\\', "/");
        let parts =
            normalize(&p).ok_or_else(|| format!("{path}: outside the workspace, or not relative to it: give the path relative to the workspace folder"))?;
        let rel = parts.join("/");
        let abs = parts.iter().fold(self.root.clone(), |acc, s| acc.join(s));
        Ok(Target { rel, abs })
    }

    /// The first segment of `rel` that is a symbolic link, looked at on disk from the workspace
    /// folder down: the folders on the way, and the last segment too when `last`. A segment that
    /// is not there ends the walk (what follows it does not exist yet).
    pub fn first_link<'a>(&self, rel: &'a str, last: bool) -> std::io::Result<Option<&'a str>> {
        let parts: Vec<&str> = rel.split('/').filter(|s| !s.is_empty()).collect();
        let checked = if last { parts.len() } else { parts.len().saturating_sub(1) };
        let mut at = self.root.clone();
        for seg in &parts[..checked] {
            at.push(seg);
            match std::fs::symlink_metadata(&at) {
                Ok(m) if m.file_type().is_symlink() => return Ok(Some(seg)),
                Ok(_) => {}
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
                Err(e) => return Err(e),
            }
        }
        Ok(None)
    }

    /// Refuses a change through a symbolic link, anywhere in `rel` (the last segment too when
    /// `last`): [`refuse_git`] reads names only, and a link `g -> .git` would carry a write into
    /// Git's own folder. `what` ends the refusal: "nothing was changed".
    pub fn refuse_links(&self, rel: &str, last: bool, what: &str) -> Result<(), String> {
        match self.first_link(rel, last) {
            Ok(None) => Ok(()),
            Ok(Some(seg)) => Err(format!(
                "{rel} goes through a link ({seg}): Files does not change anything through a link; {what}"
            )),
            Err(e) => Err(io_error(rel, &e)),
        }
    }

    /// The path relative to the workspace of a file found by a walk.
    pub fn rel_of(&self, abs: &Path) -> String {
        abs.strip_prefix(&self.root)
            .map(|r| r.to_string_lossy().replace('\\', "/"))
            .unwrap_or_else(|_| abs.to_string_lossy().into_owned())
    }
}

/// Refuses a path with a `.git` segment, a folder or the file a worktree has: Git's own state,
/// which Files never changes (a hook or `.git/config` runs a program outside the sandbox). Every
/// change Files makes (create, rename, delete, `edit`, `write`) checks its path here, and with
/// [`Workspace::refuse_links`], since a name says nothing of where a link leads. A disk that
/// ignores case or trailing dots and spaces (Windows, macOS) names `.git` as `.GIT` or `.git.`,
/// and Windows has `GIT~1` for it: those count.
pub fn refuse_git(rel: &str) -> Result<(), String> {
    let is_git = |s: &str| {
        // NTFS stream names (`.git::$INDEX_ALLOCATION`, `.git:stream`) open the entry itself.
        let s = s.split(':').next().unwrap_or(s);
        let s = s.trim_end_matches(['.', ' ']);
        s.eq_ignore_ascii_case(".git") || s.eq_ignore_ascii_case("git~1")
    };
    if rel.split(['/', '\\']).any(is_git) {
        return Err(".git is Git's own folder: Files does not change it".into());
    }
    Ok(())
}

/// The segments of a `/`-separated path relative to the workspace, `.` and empty ones dropped and
/// `..` resolved; `None` for an absolute path (a leading `/` or `~`, a drive letter) or one that
/// climbs out of the folder. Pure: nothing is looked at on disk.
pub fn normalize(path: &str) -> Option<Vec<&str>> {
    if path.starts_with('/') || path.starts_with('~') || path.as_bytes().get(1) == Some(&b':') {
        return None;
    }
    let mut parts: Vec<&str> = Vec::new();
    for seg in path.split('/') {
        match seg {
            "" | "." => {}
            ".." => {
                parts.pop()?;
            }
            s => parts.push(s),
        }
    }
    Some(parts)
}

/// An optional whole number of at least `min` as a `usize`, refused when it does not fit (on
/// wasm32 a `usize` is 32 bits, and `as` would wrap it).
pub fn opt_usize(args: &papote_plugin_sdk::Args, key: &str, min: u64) -> Result<Option<usize>, String> {
    args.opt_int_at_least(key, min)?
        .map(|n| usize::try_from(n).map_err(|_| format!("{key} is too large: {n}")))
        .transpose()
}

/// What [`clip`] counts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Unit {
    /// UTF-8 bytes, cut at a character boundary.
    Bytes,
    /// Unicode scalar values.
    Chars,
}

/// Where [`clip`] by [`Unit::Bytes`] cuts `text`: its length when it fits in `cap`, else the
/// last character boundary at or before `cap`.
pub fn byte_cut(text: &str, cap: usize) -> usize {
    if text.len() <= cap {
        return text.len();
    }
    (0..=cap).rev().find(|&i| text.is_char_boundary(i)).unwrap_or(0)
}

/// At most `cap` of `unit` of `text`, with an ellipsis when it was cut.
pub fn clip(text: &str, cap: usize, unit: Unit) -> String {
    let end = match unit {
        Unit::Bytes if text.len() <= cap => return text.to_owned(),
        Unit::Bytes => byte_cut(text, cap),
        Unit::Chars => match text.char_indices().nth(cap) {
            Some((i, _)) => i,
            None => return text.to_owned(),
        },
    };
    format!("{}…", &text[..end])
}

pub use papote_plugin_sdk::{Hasher, version_of};

/// Decision 6: a NUL byte in the first 8 KB means binary.
pub fn is_binary(head: &[u8]) -> bool {
    head[..head.len().min(BINARY_PROBE)].contains(&0)
}

/// The first 8 KB of a file.
pub fn head(path: &Path) -> std::io::Result<Vec<u8>> {
    let mut buf = Vec::with_capacity(BINARY_PROBE);
    File::open(path)?.take(BINARY_PROBE as u64).read_to_end(&mut buf)?;
    Ok(buf)
}

/// One line of a file as text: UTF-8, else each byte as Latin-1 (the guessed encoding of F1),
/// without its line ending.
pub fn line_text(raw: &[u8]) -> (String, bool) {
    let raw = raw.strip_suffix(b"\n").unwrap_or(raw);
    let raw = raw.strip_suffix(b"\r").unwrap_or(raw);
    match std::str::from_utf8(raw) {
        Ok(s) => (s.to_owned(), true),
        Err(_) => (raw.iter().map(|&b| b as char).collect(), false),
    }
}

/// The most of one line Files holds when it reads a file a line at a time: past it a line is
/// cut (a dump's or a minified bundle's one line of hundreds of MB would pass the component's
/// 256 MiB, a trap rather than an error). Above any answer's size (`maxReadKB` is at most 3 MiB).
pub const LINE_MAX: usize = 8 * 1024 * 1024;

/// Reads one line, to its `\n` included: `seen` gets every byte of it, `buf` keeps the first
/// `cap` (cut back to a whole UTF-8 character when the line was cut). Answers the line's whole
/// length, 0 at the end of the file, and whether `buf` holds all of it.
pub fn read_line(reader: &mut impl BufRead, buf: &mut Vec<u8>, cap: usize, mut seen: impl FnMut(&[u8])) -> std::io::Result<(usize, bool)> {
    buf.clear();
    let mut total = 0;
    loop {
        let available = reader.fill_buf()?;
        if available.is_empty() {
            break;
        }
        let (chunk, done) = match available.iter().position(|&b| b == b'\n') {
            Some(i) => (&available[..=i], true),
            None => (available, false),
        };
        seen(chunk);
        let room = cap.saturating_sub(buf.len());
        buf.extend_from_slice(&chunk[..chunk.len().min(room)]);
        let n = chunk.len();
        reader.consume(n);
        total += n;
        if done {
            break;
        }
    }
    let whole = buf.len() == total;
    if !whole {
        cut_at_char(buf);
    }
    Ok((total, whole))
}

/// Drops a UTF-8 character left incomplete at the end of `buf` by a cut, so the rest still reads
/// as UTF-8.
fn cut_at_char(buf: &mut Vec<u8>) {
    let tail = buf.len().saturating_sub(4);
    if let Some(start) = (tail..buf.len()).rev().find(|&i| buf[i] & 0xC0 != 0x80) {
        let need = match buf[start] {
            b if b >= 0xF0 => 4,
            b if b >= 0xE0 => 3,
            b if b >= 0xC0 => 2,
            _ => 1,
        };
        if buf.len() - start < need {
            buf.truncate(start);
        }
    }
}

/// Reads a file line by line, hashing all of it: `each` gets the line number and the raw
/// line (with its ending; cut at [`LINE_MAX`]) and answers whether it still wants lines; the
/// file is read to its end anyway, for the version. Answers the version and the line count.
pub fn scan(path: &Path, mut each: impl FnMut(usize, &[u8]) -> bool) -> std::io::Result<(String, usize)> {
    let mut reader = BufReader::with_capacity(64 * 1024, File::open(path)?);
    let mut hasher = Hasher::default();
    let mut buf = Vec::new();
    let mut n = 0;
    let mut wanted = true;
    loop {
        // A line no one wants is only hashed.
        let cap = if wanted { LINE_MAX } else { 0 };
        if read_line(&mut reader, &mut buf, cap, |b| hasher.update(b))?.0 == 0 {
            break;
        }
        n += 1;
        if wanted {
            wanted = each(n, &buf);
        }
    }
    Ok((hasher.finish(), n))
}

/// What a binary file is, from its first bytes.
pub fn binary_type(head: &[u8], path: &Path) -> String {
    let magic: &[(&[u8], &str)] = &[
        (b"\x89PNG\r\n\x1a\n", "PNG image"),
        (b"\xff\xd8\xff", "JPEG image"),
        (b"GIF8", "GIF image"),
        (b"SQLite format 3\0", "SQLite 3 database"),
        (b"%PDF", "PDF document"),
        (b"PK\x03\x04", "ZIP archive"),
        (b"\x1f\x8b", "gzip archive"),
        (b"\0asm", "WebAssembly module"),
        (b"\x7fELF", "ELF executable"),
        (b"MZ", "Windows executable"),
    ];
    if head.len() >= 12 && &head[..4] == b"RIFF" && &head[8..12] == b"WEBP" {
        return "WebP image".into();
    }
    for (m, name) in magic {
        if head.starts_with(m) {
            return (*name).into();
        }
    }
    match path.extension().and_then(|e| e.to_str()) {
        Some(ext) => format!("binary .{ext} file"),
        None => "binary file".into(),
    }
}

/// A size for people: `48.2 MB`.
pub fn human_size(bytes: u64) -> String {
    const UNITS: [&str; 4] = ["KB", "MB", "GB", "TB"];
    if bytes < 1024 {
        return format!("{bytes} B");
    }
    let mut v = bytes as f64 / 1024.0;
    let mut unit = 0;
    while v >= 1024.0 && unit < UNITS.len() - 1 {
        v /= 1024.0;
        unit += 1;
    }
    format!("{v:.1} {}", UNITS[unit])
}

/// The name of the temporary file a write goes through, beside `path`: hidden, and unique to
/// this write, so two writes never share one and a file of that name is never overwritten.
fn temp_beside(path: &Path) -> std::io::Result<PathBuf> {
    use std::sync::atomic::{AtomicU64, Ordering};
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let name = path.file_name().ok_or_else(|| std::io::Error::other("no file name"))?.to_string_lossy();
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.subsec_nanos())
        .unwrap_or(0);
    let n = NEXT.fetch_add(1, Ordering::Relaxed);
    Ok(path.with_file_name(format!(".{name}.{nanos:x}{n:x}.files-tmp")))
}

/// Writes `bytes` to a new temporary file beside `path`, then renames it over `path`, so a
/// write cut off part-way (a crash, a full disk, the runner's kill at a timeout) leaves the old
/// content or the new, never a truncated file. The temporary file is removed on a failure.
///
/// A symbolic link is written through, in place (a rename would replace the link itself): only
/// the Files tab's save gets here with one, since every other change refuses links
/// ([`Workspace::refuse_links`]).
///
/// A script (a file that starts with `#!`) is written in place too, keeping its file and so its
/// executable bit: the component is built for WASI, which can neither read nor set a mode, and a
/// fresh temporary file renamed over it would leave `build.sh` not executable. That write is not
/// atomic: a cut-off leaves the script part written.
pub fn write_atomic(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    if std::fs::symlink_metadata(path).is_ok_and(|m| m.file_type().is_symlink()) {
        return std::fs::write(path, bytes);
    }
    if is_script(path) {
        return write_in_place(path, bytes);
    }
    let temp = temp_beside(path)?;
    let written = (|| {
        let mut f = std::fs::OpenOptions::new().write(true).create_new(true).open(&temp)?;
        std::io::Write::write_all(&mut f, bytes)?;
        f.sync_all()?;
        drop(f);
        keep_executable(path, &temp);
        std::fs::rename(&temp, path)
    })();
    if written.is_err() {
        let _ = std::fs::remove_file(&temp);
    }
    written
}

/// A regular file (not a link) whose first bytes are `#!`.
fn is_script(path: &Path) -> bool {
    if !std::fs::symlink_metadata(path).is_ok_and(|m| m.is_file()) {
        return false;
    }
    let mut start = [0u8; 2];
    File::open(path).and_then(|mut f| f.read_exact(&mut start)).is_ok() && &start == b"#!"
}

/// Writes over the file itself: its bytes first, then its length, so it keeps its inode, mode
/// and owner.
fn write_in_place(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    let mut f = std::fs::OpenOptions::new().write(true).open(path)?;
    std::io::Write::write_all(&mut f, bytes)?;
    f.set_len(bytes.len() as u64)?;
    f.sync_all()
}

/// An executable file stays executable where the mode can be read (native Unix, the tests): the
/// temporary file takes the executable bits of the file it replaces; best effort. Never the
/// read-only bit: it would make the temporary file impossible to remove when the rename over a
/// read-only file fails. The component has no mode: there [`write_atomic`] keeps scripts.
#[cfg(unix)]
fn keep_executable(path: &Path, temp: &Path) {
    use std::os::unix::fs::PermissionsExt;
    if let (Ok(old), Ok(new)) = (std::fs::metadata(path), std::fs::metadata(temp)) {
        let mode = new.permissions().mode() | (old.permissions().mode() & 0o111);
        let _ = std::fs::set_permissions(temp, std::fs::Permissions::from_mode(mode));
    }
}

#[cfg(not(unix))]
fn keep_executable(_path: &Path, _temp: &Path) {}

/// Creates `path` with `bytes`, never over an existing entry (`AlreadyExists` then), and never
/// leaving it half written: the name is taken empty first, then the content is renamed over it.
/// When the content cannot be written, the empty file taken is removed again, unless something
/// wrote in it meanwhile: a name it took stays only when its removal fails too.
pub fn create_atomic(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    std::fs::OpenOptions::new().write(true).create_new(true).open(path)?;
    if bytes.is_empty() {
        return Ok(());
    }
    let written = write_atomic(path, bytes);
    if written.is_err() && std::fs::symlink_metadata(path).is_ok_and(|m| m.is_file() && m.len() == 0) {
        let _ = std::fs::remove_file(path);
    }
    written
}

/// The longest name of one file or folder a disk takes: 255 bytes of UTF-8 on Linux and macOS,
/// 255 UTF-16 units on Windows. A name over 255 UTF-16 units is over both.
pub const NAME_MAX: usize = 255;

/// The refusal of a name too long (`segment`): its start is quoted, since the whole would fill
/// the message.
pub fn name_too_long(segment: &str) -> String {
    let start: String = segment.chars().take(24).collect();
    format!(
        "this name is too long: a file or folder name can have at most {NAME_MAX} letters without accents, fewer with accents or in other scripts on some disks (it starts “{start}…”)"
    )
}

/// An IO error as the agent reads it. The disk's refusal of a name over its limit (a segment of
/// `rel` over [`NAME_MAX`] bytes) reads as [`name_too_long`].
pub fn io_error(rel: &str, e: &std::io::Error) -> String {
    let longest = rel.split('/').max_by_key(|s| s.len()).unwrap_or(rel);
    match e.kind() {
        std::io::ErrorKind::NotFound => format!("file not found: {rel}"),
        std::io::ErrorKind::PermissionDenied => {
            format!("{rel}: refused by the Papote sandbox or the system: {e}")
        }
        std::io::ErrorKind::InvalidFilename if longest.len() > NAME_MAX => name_too_long(longest),
        _ => format!("{rel}: {e}"),
    }
}
