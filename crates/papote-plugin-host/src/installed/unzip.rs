//! Unpacking a plugin zip safely (wiki: Updates and distribution › Installing from a folder or a
//! zip). Blocking.
//!
//! Every entry is checked before anything of it is written:
//! - its name is relative and stays inside: no leading `/`, no drive, no `..` (zip-slip);
//! - it is a plain file or folder: no link, device, pipe or socket (by its Unix mode);
//! - its name is one any OS can hold: UTF-8, no `:` (a Windows stream) or `\`, no Windows
//!   device name (`CON`, `NUL`, `COM1`…), no part ending in a dot or a space;
//! - it is new: a file is created, never opened over one (two entries of one path).
//!
//! A macOS Finder zip's litter (the `__MACOSX/` folder of resource forks, `.DS_Store` files) is
//! skipped wherever it is, before any check: nothing of it is written, so it is neither a
//! second top folder hiding `plugin.json` nor part of the package.
//!
//! The sizes the zip declares are not trusted: the bytes written are counted against
//! [`super::package::Limits`], so a zip bomb stops at the cap. A failure leaves what was
//! written for the caller to remove with its temporary folder.

use super::package::Limits;
use papote_core::plugin::install_package::{PackageRefusal, UnsafeEntry};
use sha2::{Digest, Sha256};
use std::fs;
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};

/// The Unix file type bits of a mode, and the two kinds a package may hold.
const TYPE_MASK: u32 = 0o170_000;
const TYPE_FILE: u32 = 0o100_000;
const TYPE_DIR: u32 = 0o040_000;
const TYPE_LINK: u32 = 0o120_000;

/// The SHA-256 of the file at `path`, lowercase hex. Blocking.
pub(crate) fn file_sha256(path: &Path) -> io::Result<String> {
    let mut hash = Sha256::new();
    let mut file = fs::File::open(path)?;
    io::copy(&mut file, &mut hash)?;
    Ok(hash.finalize().iter().map(|b| format!("{b:02x}")).collect())
}

/// Unpacks the zip at `zip` into `to` (made here, absent before), under `limits`.
pub(crate) fn unzip(zip: &Path, to: &Path, limits: Limits) -> Result<(), PackageRefusal> {
    let file = fs::File::open(zip).map_err(unreadable)?;
    let mut archive = zip::ZipArchive::new(io::BufReader::new(file)).map_err(bad_zip)?;
    if archive.len() as u64 > limits.entries {
        return Err(PackageRefusal::TooManyEntries {
            limit: limits.entries,
        });
    }
    fs::create_dir(to).map_err(unreadable)?;
    let mut left = limits.bytes;
    for i in 0..archive.len() {
        let mut entry = archive.by_index(i).map_err(bad_zip)?;
        let name = entry.name().to_owned();
        if is_finder_litter(&name) {
            continue;
        }
        let refuse = |kind| PackageRefusal::UnsafeEntry {
            entry: name.clone(),
            kind,
        };
        let parts = parts_of(&name).map_err(refuse)?;
        let mode = entry.unix_mode();
        let folder = is_folder(mode, entry.is_symlink(), entry.is_dir()).map_err(refuse)?;
        if parts.is_empty() {
            continue; // `./` or `/`-only names already refused; an empty folder entry.
        }
        let target = within(to, &parts).map_err(refuse)?;
        if folder {
            make_folder(&target, &refuse)?;
            continue;
        }
        let mut out = new_file(&target, &refuse)?;
        let written = copy_capped(&mut entry, &mut out, left, limits.bytes)?;
        left -= written;
    }
    Ok(())
}

/// Whether an entry (its Unix `mode`, whether the zip calls it a `symlink` or a `dir`) is a
/// folder rather than a file; refused when it is a link, or a device, pipe or socket.
fn is_folder(mode: Option<u32>, symlink: bool, dir: bool) -> Result<bool, UnsafeEntry> {
    let kind = mode.map(|m| m & TYPE_MASK).unwrap_or(0);
    if symlink || kind == TYPE_LINK {
        return Err(UnsafeEntry::Link);
    }
    if kind != 0 && kind != TYPE_FILE && kind != TYPE_DIR {
        return Err(UnsafeEntry::Device);
    }
    Ok(dir || kind == TYPE_DIR)
}

/// Makes the folder `target` (and those above it); refused when a file of that path was
/// written already.
fn make_folder(
    target: &Path,
    refuse: &dyn Fn(UnsafeEntry) -> PackageRefusal,
) -> Result<(), PackageRefusal> {
    if target.is_file() {
        return Err(refuse(UnsafeEntry::Duplicate));
    }
    fs::create_dir_all(target).map_err(unreadable)
}

/// Creates the file `target`, never opened over one: a second entry of its path is refused.
fn new_file(
    target: &Path,
    refuse: &dyn Fn(UnsafeEntry) -> PackageRefusal,
) -> Result<fs::File, PackageRefusal> {
    if let Some(parent) = target.parent() {
        fs::create_dir_all(parent).map_err(unreadable)?;
    }
    match fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(target)
    {
        Ok(out) => Ok(out),
        Err(e) if e.kind() == io::ErrorKind::AlreadyExists => Err(refuse(UnsafeEntry::Duplicate)),
        Err(e) => Err(unreadable(e)),
    }
}

/// Whether the entry `name` is what the macOS Finder adds to a zip it makes: anything under a
/// `__MACOSX` folder, or a `.DS_Store` file, at any depth.
fn is_finder_litter(name: &str) -> bool {
    name.split('/')
        .any(|part| part == "__MACOSX" || part == ".DS_Store")
}

/// Copies `from` into `to`, at most `left` bytes: refused [`PackageRefusal::TooLarge`] (of the
/// package's `limit`) past them. A read error (a bad checksum, broken compression) is the zip's fault.
fn copy_capped(
    from: &mut impl Read,
    to: &mut fs::File,
    left: u64,
    limit: u64,
) -> Result<u64, PackageRefusal> {
    let mut buf = [0u8; 64 * 1024];
    let mut written = 0u64;
    loop {
        let n = from.read(&mut buf).map_err(bad_zip)?;
        if n == 0 {
            return Ok(written);
        }
        written += n as u64;
        if written > left {
            return Err(PackageRefusal::TooLarge { limit });
        }
        to.write_all(&buf[..n]).map_err(unreadable)?;
    }
}

/// The parts of an entry's name, `/`-separated, without empty and `.` parts; refused when it
/// could leave the folder or names what no OS should hold.
pub(crate) fn parts_of(name: &str) -> Result<Vec<String>, UnsafeEntry> {
    let bytes = name.as_bytes();
    let drive = bytes.len() >= 2 && bytes[1] == b':' && bytes[0].is_ascii_alphabetic();
    if name.starts_with('/') || name.starts_with('\\') || drive {
        return Err(UnsafeEntry::Outside);
    }
    if name.contains(['\\', ':', '\0']) {
        return Err(UnsafeEntry::BadName);
    }
    let mut parts = Vec::new();
    for part in name.split('/') {
        match part {
            "" | "." => {}
            ".." => return Err(UnsafeEntry::Outside),
            _ if is_device_name(part) || part.ends_with(['.', ' ']) => {
                return Err(UnsafeEntry::BadName);
            }
            _ => parts.push(part.to_owned()),
        }
    }
    Ok(parts)
}

/// `root` joined with `parts`, which [`parts_of`] checked; refused if a part still is not a
/// plain name here.
fn within(root: &Path, parts: &[String]) -> Result<PathBuf, UnsafeEntry> {
    let mut path = root.to_owned();
    for part in parts {
        let mut it = Path::new(part).components();
        match (it.next(), it.next()) {
            (Some(std::path::Component::Normal(_)), None) => path.push(part),
            _ => return Err(UnsafeEntry::Outside),
        }
    }
    Ok(path)
}

/// Whether `part` is a Windows device name (`CON`, `PRN`, `AUX`, `NUL`, `COM0`-`COM9`,
/// `LPT0`-`LPT9`), whatever its case or extension: writing one would open the device.
fn is_device_name(part: &str) -> bool {
    let stem = part.split('.').next().unwrap_or(part).trim_end();
    let upper = stem.to_ascii_uppercase();
    match upper.as_str() {
        "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$" => true,
        _ => {
            let (Some(head), Some(tail)) = (upper.get(..3), upper.get(3..)) else {
                return false;
            };
            let mut digits = tail.chars();
            (head == "COM" || head == "LPT")
                && digits
                    .next()
                    .is_some_and(|c| c.is_ascii_digit() || "¹²³".contains(c))
                && digits.next().is_none()
        }
    }
}

fn bad_zip(e: impl std::fmt::Display) -> PackageRefusal {
    PackageRefusal::BadZip {
        message: e.to_string(),
    }
}

pub(crate) fn unreadable(e: impl std::fmt::Display) -> PackageRefusal {
    PackageRefusal::Unreadable {
        message: e.to_string(),
    }
}
