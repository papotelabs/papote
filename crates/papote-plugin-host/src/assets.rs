//! The images a manifest declares (logo, screenshots, images of `about`) and its agent files,
//! as the disk has them.
//!
//! At load, an image that is missing, leads outside the plugin folder (a symlink, a junction),
//! is over its size cap or does not start like its kind is **dropped with a warning**; the
//! plugin still loads (wiki: Plugin manifest, Store page). The same checks run again when the
//! shell asks for the image (`plugin.asset`), since the file may have changed since.

use papote_core::agent_file::{AgentText, MAX_AGENT_FILE};
use papote_core::plugin::manifest::Manifest;
use papote_core::plugin::names::check_relative_path;
use papote_core::plugin::store_page::ImageKind;
use std::io::Read;
use std::path::{Path, PathBuf};

/// Largest PNG, JPEG or WebP served.
pub const MAX_IMAGE: u64 = 2 * 1024 * 1024;
/// Largest SVG served.
pub const MAX_SVG: u64 = 512 * 1024;

fn cap(kind: ImageKind) -> u64 {
    match kind {
        ImageKind::Svg => MAX_SVG,
        _ => MAX_IMAGE,
    }
}

/// The file of `path` if it is a regular file inside `dir`, under its cap, starting like
/// `kind`; why not otherwise.
fn open(dir: &Path, path: &str, kind: ImageKind) -> Result<PathBuf, String> {
    check_relative_path(path)?;
    let root = dir.canonicalize().map_err(|e| e.to_string())?;
    let file = dir
        .join(path)
        .canonicalize()
        .map_err(|_| format!("{path:?} does not exist"))?;
    if !file.starts_with(&root) {
        return Err(format!("{path:?} leads outside the plugin folder"));
    }
    let meta = std::fs::metadata(&file).map_err(|e| e.to_string())?;
    if !meta.is_file() {
        return Err(format!("{path:?} is not a file"));
    }
    if meta.len() > cap(kind) {
        return Err(format!("{path:?} is over {} bytes", cap(kind)));
    }
    let mut head = Vec::with_capacity(16);
    std::fs::File::open(&file)
        .and_then(|f| f.take(64).read_to_end(&mut head))
        .map_err(|e| e.to_string())?;
    if !kind.matches(&head) {
        return Err(format!("{path:?} is not a {} file", kind.mime()));
    }
    Ok(file)
}

/// The bytes of a declared image, checked as at load. Blocking.
pub(crate) fn read(dir: &Path, path: &str, kind: ImageKind) -> Result<Vec<u8>, String> {
    let file = open(dir, path, kind)?;
    let changed = || format!("{path:?} changed while it was read");
    let bytes = crate::files::read_capped(&file, cap(kind)).map_err(|e| match e {
        crate::files::ReadError::Io(e) => e.to_string(),
        crate::files::ReadError::TooLarge(_) => changed(),
    })?;
    if !kind.matches(&bytes) {
        return Err(changed());
    }
    Ok(bytes)
}

fn usable(dir: &Path, path: &str) -> Result<(), String> {
    let kind = ImageKind::of(path).ok_or_else(|| format!("{path:?} is not an image"))?;
    open(dir, path, kind).map(|_| ())
}

/// Drops the declared images the disk does not back, with a warning each. Blocking.
pub(crate) fn check(dir: &Path, m: &mut Manifest) {
    if let Some(logo) = &m.logo
        && let Err(e) = usable(dir, logo)
    {
        m.warnings.push(format!("logo: {e}; dropped"));
        m.logo = None;
    }
    let mut kept = Vec::new();
    for (i, shot) in std::mem::take(&mut m.store.screenshots)
        .into_iter()
        .enumerate()
    {
        match usable(dir, &shot.path) {
            Ok(()) => kept.push(shot),
            Err(e) => m.warnings.push(format!("screenshots[{i}]: {e}; dropped")),
        }
    }
    m.store.screenshots = kept;
    let broken = m
        .store
        .about_images
        .iter()
        .find_map(|p| usable(dir, p).err());
    if let Some(e) = broken {
        m.warnings.push(format!("about: image {e}; dropped"));
        m.store.about = None;
        m.store.about_images.clear();
    }
}

/// The bare names of the agent files `patterns` find (their file names without `.md`), for
/// the store page. Blocking.
pub(crate) fn agent_names(dir: &Path, patterns: &[String]) -> Vec<String> {
    let mut out: Vec<String> = agent_paths(dir, patterns)
        .iter()
        .filter_map(|p| Path::new(p).file_stem())
        .map(|s| s.to_string_lossy().into_owned())
        .collect();
    out.sort();
    out.dedup();
    out
}

/// The agent files `patterns` find, read, for [`papote_core::plugin::PluginHost::agent_files`]:
/// paths relative to the plugin folder; one too large or not UTF-8 carries its error. Blocking.
pub(crate) fn agent_texts(dir: &Path, patterns: &[String]) -> Vec<AgentText> {
    let Ok(root) = dir.canonicalize() else {
        return Vec::new();
    };
    agent_paths(dir, patterns)
        .into_iter()
        .map(|path| {
            let text = agent_text(&root, &dir.join(&path));
            AgentText { path, text }
        })
        .collect()
}

/// The text of one agent file: resolved once more and read through that resolved path, so a
/// link swapped in since [`agent_paths`] looked is refused, and read only up to its cap.
fn agent_text(root: &Path, file: &Path) -> Result<String, String> {
    let real = file.canonicalize().map_err(|e| e.to_string())?;
    if !real.starts_with(root) {
        return Err("it leads outside the plugin folder".to_owned());
    }
    let bytes = crate::files::read_capped(&real, MAX_AGENT_FILE as u64).map_err(|e| match e {
        crate::files::ReadError::TooLarge(_) => {
            format!("it is larger than {} KiB", MAX_AGENT_FILE / 1024)
        }
        crate::files::ReadError::Io(e) => e.to_string(),
    })?;
    String::from_utf8(bytes).map_err(|_| "it is not UTF-8 text".to_owned())
}

/// The agent files `patterns` find, relative to `dir` and sorted: a file path
/// (`agents/review.md`) or a folder and a suffix (`agents/*.md`). Other patterns find nothing
/// (no full glob yet), and nothing outside the plugin folder is listed. Blocking.
pub(crate) fn agent_paths(dir: &Path, patterns: &[String]) -> Vec<String> {
    let Ok(root) = dir.canonicalize() else {
        return Vec::new();
    };
    let mut out: Vec<String> = patterns
        .iter()
        .flat_map(|pattern| pattern_paths(dir, &root, pattern))
        .collect();
    out.sort();
    out.dedup();
    out
}

/// The files of `dir` (canonical `root`) one pattern of [`agent_paths`] finds. Blocking.
fn pattern_paths(dir: &Path, root: &Path, pattern: &str) -> Vec<String> {
    let (folder, file) = pattern.rsplit_once('/').unwrap_or(("", pattern));
    let folder_ok = folder.is_empty() || check_relative_path(folder).is_ok();
    if !folder_ok || folder.contains('*') {
        return Vec::new();
    }
    match file.split_once('*') {
        None if check_relative_path(pattern).is_ok() => match is_inside(root, &dir.join(pattern)) {
            true => vec![pattern.to_owned()],
            false => Vec::new(),
        },
        Some(("", suffix)) if !suffix.contains('*') => suffix_paths(dir, root, folder, suffix),
        _ => Vec::new(),
    }
}

/// The files of `folder` of `dir` whose name ends with `suffix`, as `<folder>/<name>`.
fn suffix_paths(dir: &Path, root: &Path, folder: &str, suffix: &str) -> Vec<String> {
    let Ok(list) = std::fs::read_dir(dir.join(folder)) else {
        return Vec::new();
    };
    list.flatten()
        .map(|e| e.path())
        .filter_map(|path| {
            let name = path.file_name()?.to_str()?;
            let found = name.ends_with(suffix) && is_inside(root, &path);
            found.then(|| match folder {
                "" => name.to_owned(),
                _ => format!("{folder}/{name}"),
            })
        })
        .collect()
}

/// Whether `path` is a file inside `root` once links are followed.
fn is_inside(root: &Path, path: &Path) -> bool {
    path.canonicalize()
        .is_ok_and(|c| c.starts_with(root) && c.is_file())
}
