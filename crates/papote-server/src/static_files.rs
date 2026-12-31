//! The built shell served over HTTP from `--shell-dir`: strict path handling (nothing outside
//! the folder is ever read), the SPA's fallback to `index.html`, and the right `Content-Type`.
//!
//! A request path is refused (not looked up at all) when it has an empty, `.`, `..` or hidden
//! (dot-leading) segment, a backslash, a colon (a drive letter or an NTFS stream), a control
//! character, a percent sign left after one decoding, a Windows device name or a trailing space
//! or dot. What remains is resolved to its real path (symbolic links and junctions followed)
//! and must still be under the folder's real path, and not hidden there either.

use std::io;
use std::path::{Component, Path, PathBuf};

/// The biggest file served.
pub const MAX_FILE: u64 = 64 * 1024 * 1024;

/// The shell's folder.
#[derive(Debug, Clone)]
pub struct ShellDir {
    root: PathBuf,
    index: PathBuf,
}

/// What a request path is.
#[derive(Debug, PartialEq, Eq)]
pub enum Lookup {
    /// Serve this file (its real path).
    File(PathBuf),
    /// Nothing there.
    NotFound,
    /// The path is not acceptable (a 400).
    Bad,
}

impl ShellDir {
    /// Opens `dir`: its real path is the root, and it must hold an `index.html`.
    pub fn open(dir: &Path) -> io::Result<Self> {
        let root = std::fs::canonicalize(dir)?;
        let index = std::fs::canonicalize(root.join("index.html")).map_err(|e| {
            io::Error::new(
                e.kind(),
                format!(
                    "{} has no index.html: is it the built shell?",
                    root.display()
                ),
            )
        })?;
        if !index.starts_with(&root) {
            return Err(io::Error::other("index.html is outside the shell folder"));
        }
        Ok(Self { root, index })
    }

    /// The file for a request target (`/path?query`).
    pub async fn resolve(&self, target: &str) -> Lookup {
        let segments = match parse(target) {
            Parsed::Segments(s) => s,
            // A broken escape in a page address: the SPA's own not-found page; no file is looked up.
            Parsed::Malformed { route: true } => return Lookup::File(self.index.clone()),
            Parsed::Malformed { route: false } | Parsed::Refused => return Lookup::Bad,
        };
        let Some(last) = segments.last() else {
            return Lookup::File(self.index.clone());
        };
        // A page route of the SPA has no extension; a missing asset is a 404, never the index.
        let route = !last.contains('.');
        let mut path = self.root.clone();
        path.extend(&segments);
        let Ok(real) = tokio::fs::canonicalize(&path).await else {
            return if route {
                Lookup::File(self.index.clone())
            } else {
                Lookup::NotFound
            };
        };
        let Ok(inside) = real.strip_prefix(&self.root) else {
            return Lookup::NotFound;
        };
        let hidden = inside.components().any(|c| match c {
            Component::Normal(n) => n.to_str().is_none_or(|n| n.starts_with('.')),
            _ => true,
        });
        if hidden {
            return Lookup::NotFound;
        }
        match tokio::fs::metadata(&real).await {
            Ok(m) if m.is_file() => Lookup::File(real),
            // A folder is no listing: the SPA's page.
            Ok(m) if m.is_dir() => Lookup::File(self.index.clone()),
            _ => Lookup::NotFound,
        }
    }
}

/// Opens a file [`ShellDir::resolve`] found, with its length (taken from the open file, not from
/// the path: what is sent is what was checked); `None` when it is gone, not a file, or over
/// [`MAX_FILE`]. The caller streams it; it is never read whole into memory.
pub async fn open_file(path: &Path) -> Option<(tokio::fs::File, u64)> {
    let file = tokio::fs::File::open(path).await.ok()?;
    let meta = file.metadata().await.ok()?;
    if !meta.is_file() || meta.len() > MAX_FILE {
        return None;
    }
    Some((file, meta.len()))
}

/// The decoded, checked segments of a request target; `None` for one that is refused.
pub fn segments(target: &str) -> Option<Vec<String>> {
    match parse(target) {
        Parsed::Segments(s) => Some(s),
        Parsed::Malformed { .. } | Parsed::Refused => None,
    }
}

/// What a request target is made of.
enum Parsed {
    Segments(Vec<String>),
    /// Refused only because a segment holds a `%` not followed by two hex digits; `route` when
    /// the last raw segment has no '.'.
    Malformed {
        route: bool,
    },
    Refused,
}

/// How one segment fares.
enum Seg {
    Ok(String),
    Malformed,
    Refused,
}

fn parse(target: &str) -> Parsed {
    let path = target.split_once('?').map_or(target, |(p, _)| p);
    if path.contains('#') {
        return Parsed::Refused;
    }
    let Some(rest) = path.strip_prefix('/') else {
        return Parsed::Refused;
    };
    if rest.is_empty() {
        return Parsed::Segments(Vec::new());
    }
    let rest = rest.strip_suffix('/').unwrap_or(rest);
    let mut out = Vec::new();
    let mut malformed = false;
    for raw in rest.split('/') {
        match segment(raw) {
            Seg::Ok(s) => out.push(s),
            Seg::Malformed => malformed = true,
            Seg::Refused => return Parsed::Refused,
        }
    }
    if malformed {
        let last = rest.rsplit('/').next().unwrap_or_default();
        return Parsed::Malformed {
            route: !last.contains('.'),
        };
    }
    Parsed::Segments(out)
}

fn segment(raw: &str) -> Seg {
    // Only a mistyped escape is a page address gone wrong; bytes that are not UTF-8 (an overlong
    // `/` or `.`) stay a refusal.
    let decoded = match percent_decode(raw) {
        Ok(decoded) => decoded,
        Err(DecodeFault::Syntax) => return Seg::Malformed,
        Err(DecodeFault::NotUtf8) => return Seg::Refused,
    };
    let bad_char = |c: char| {
        c.is_control()
            || matches!(
                c,
                '\\' | '/' | ':' | '*' | '?' | '"' | '<' | '>' | '|' | '%'
            )
    };
    let stem = decoded
        .split('.')
        .next()
        .unwrap_or_default()
        .to_ascii_uppercase();
    let device = matches!(
        stem.as_str(),
        "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$"
    ) || (stem.len() == 4
        && (stem.starts_with("COM") || stem.starts_with("LPT"))
        && stem.as_bytes()[3].is_ascii_digit());
    let refused = decoded.is_empty()
        || decoded.len() > 255
        || decoded.starts_with('.')
        || decoded.ends_with([' ', '.'])
        || decoded.chars().any(bad_char)
        || device;
    if refused {
        Seg::Refused
    } else {
        Seg::Ok(decoded)
    }
}

/// Why a segment does not decode.
enum DecodeFault {
    /// A `%` not followed by two hex digits (`%A`, `%zz`): a mistyped address.
    Syntax,
    /// Escapes that decode to bytes that are not UTF-8 (`%ff`, an overlong `%c0%af`).
    NotUtf8,
}

fn percent_decode(raw: &str) -> Result<String, DecodeFault> {
    let bytes = raw.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' {
            let hex = raw.get(i + 1..i + 3).ok_or(DecodeFault::Syntax)?;
            if !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
                return Err(DecodeFault::Syntax);
            }
            out.push(u8::from_str_radix(hex, 16).map_err(|_| DecodeFault::Syntax)?);
            i += 3;
        } else {
            out.push(bytes[i]);
            i += 1;
        }
    }
    String::from_utf8(out).map_err(|_| DecodeFault::NotUtf8)
}

/// The `Content-Type` of a file by its extension. Text types say UTF-8.
pub fn content_type(path: &Path) -> &'static str {
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .map(str::to_ascii_lowercase);
    match ext.as_deref() {
        Some("html" | "htm") => "text/html; charset=utf-8",
        Some("js" | "mjs") => "text/javascript; charset=utf-8",
        Some("css") => "text/css; charset=utf-8",
        Some("json" | "map") => "application/json",
        Some("webmanifest") => "application/manifest+json",
        Some("svg") => "image/svg+xml",
        Some("png") => "image/png",
        Some("jpg" | "jpeg") => "image/jpeg",
        Some("gif") => "image/gif",
        Some("webp") => "image/webp",
        Some("avif") => "image/avif",
        Some("ico") => "image/x-icon",
        Some("woff") => "font/woff",
        Some("woff2") => "font/woff2",
        Some("ttf") => "font/ttf",
        Some("otf") => "font/otf",
        Some("wasm") => "application/wasm",
        Some("txt") => "text/plain; charset=utf-8",
        _ => "application/octet-stream",
    }
}

#[cfg(test)]
#[path = "static_files_tests.rs"]
mod tests;
