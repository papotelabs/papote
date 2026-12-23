//! `browser.record_start` and `browser.record_stop`, as the host answers them: the recording's
//! file is resolved against the workspace's real folder before the engine is asked
//! ([`prepare`]), so a refused path costs no recording, and the engine, which writes the video
//! as it films, is handed that absolute file in place of the plugin's relative path. The
//! engine's answers name it absolute, and [`relativize`] gives them back relative to the
//! workspace, as the screenshot's `saveTo` is ([`crate::requests_browser_save`]).
//!
//! The folders are made here, after the check, and the way is checked again: a link that came
//! between must lead to the same file. Agents' pages only: the person's page is not filmed.
//!
//! No `files.write` grant is asked of the plugin, for the reason a `saveTo` asks none: its
//! component never touches the workspace, and the file is held inside the workspace folder
//! ([`crate::workspace_target`]).

use crate::rpc_codes::REFUSED;
use crate::workspace_target::{relative_text, resolve_field};
use papote_core::plugin::browser::{BrowserAnswer, BrowserRequest, PageOwner, RECORD_EXTENSIONS};
use std::path::{Path, PathBuf};

/// For a recording request: the workspace folder its answer is made relative to. `None` for any
/// other request. A `record_start`'s path is replaced by the absolute file, whose folders now
/// exist.
///
/// # Errors
/// A `-32001` answer for the person's page, for a workspace with no folder, a path that leads
/// outside it or into a folder, or folders that cannot be made.
pub(crate) fn prepare(
    folder: Option<PathBuf>,
    owner: &PageOwner,
    request: &mut BrowserRequest,
) -> Result<Option<PathBuf>, (i64, String)> {
    let method = request.method();
    let refused = |why: String| (REFUSED, format!("{method}: {why}"));
    let start = match request {
        BrowserRequest::RecordStart(params) => Some(params),
        BrowserRequest::RecordStop => None,
        _ => return Ok(None),
    };
    if matches!(owner, PageOwner::Person) {
        return Err(refused(
            "an agent's page is recorded, not the person's".into(),
        ));
    }
    let Some(params) = start else {
        return Ok(folder);
    };
    let folder = folder.ok_or_else(|| refused("path needs a workspace with a folder".into()))?;
    let resolved = |rel: &str| resolve_field("path", &folder, rel, RECORD_EXTENSIONS);
    let target = resolved(&params.path).map_err(refused)?;
    let parent = target
        .parent()
        .ok_or_else(|| refused("path names no folder to write in".into()))?;
    std::fs::create_dir_all(parent)
        .map_err(|e| refused(format!("could not make {}: {e}", parent.display())))?;
    // A link may have come while the folders were made: the way must lead to the same file.
    if resolved(&params.path).as_ref() != Ok(&target) {
        return Err(refused(
            "path changed on the way: it no longer leads to the same file".into(),
        ));
    }
    params.path = target.to_string_lossy().into_owned();
    Ok(Some(folder))
}

/// A failure of a recording request with the workspace's folder taken off the files it names
/// (the engine knows them absolute), `/`-separated; any other failure as it is.
pub(crate) fn relativize_failure(
    folder: Option<&Path>,
    (code, why): (i64, String),
) -> (i64, String) {
    let root = folder.and_then(|f| f.canonicalize().ok());
    let Some(prefix) = root.map(|r| format!("{}{}", r.display(), std::path::MAIN_SEPARATOR)) else {
        return (code, why);
    };
    if !why.contains(&prefix) {
        return (code, why);
    }
    (code, why.replace(&prefix, "").replace('\\', "/"))
}

/// Names the file of a recording answer relative to `folder`, `/`-separated. Other answers, and
/// a file outside the folder (it moved meanwhile), are left as they are.
pub(crate) fn relativize(folder: &Path, answer: &mut BrowserAnswer) {
    let path = match answer {
        BrowserAnswer::RecordStarted(started) => &mut started.path,
        BrowserAnswer::Recorded(recorded) => &mut recorded.path,
        _ => return,
    };
    if let Some(relative) = relative_text(folder, Path::new(path.as_str())) {
        *path = relative;
    }
}

#[cfg(test)]
#[path = "requests_browser_record_tests.rs"]
mod tests;
