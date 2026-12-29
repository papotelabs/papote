//! `browser.screenshot`'s `saveTo`, as the host answers it: the target is resolved against the
//! workspace's real folder before the shot is taken ([`plan`]), so a refused path costs no
//! screenshot, and the image the engine saved in Papote's data folder is copied there once it is
//! taken ([`save`]), through a temporary file in the target's folder and a rename, so a reader
//! never sees half a file and an existing file is replaced whole. The temporary file is made new
//! ([`crate::workspace_target::fresh`]): a link planted at its name is never written through.
//!
//! No `files.write` grant is asked of the plugin: its component never touches the workspace, the
//! host writes one image on its behalf, and the target is held inside the workspace folder
//! ([`crate::workspace_target`]). The grant that governs the call is `host: browser`.

use crate::rpc_codes::REFUSED;
use crate::workspace_target::{fresh, relative_text, resolve};
use papote_core::plugin::browser::{BrowserRequest, SAVE_TO_EXTENSIONS, Screenshot};
use std::path::{Path, PathBuf};

/// Where a screenshot is to be saved, resolved.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Plan {
    folder: PathBuf,
    rel: String,
    target: PathBuf,
}

/// The target of `request`'s `saveTo` in the workspace `folder`: `None` when it names none (and
/// for any other request).
///
/// # Errors
/// A `-32001` answer when the workspace has no folder or the path leads outside it.
pub(crate) fn plan(
    folder: Option<PathBuf>,
    request: &BrowserRequest,
) -> Result<Option<Plan>, (i64, String)> {
    let BrowserRequest::Screenshot(params) = request else {
        return Ok(None);
    };
    let Some(rel) = &params.save_to else {
        return Ok(None);
    };
    let refused = |why: String| (REFUSED, format!("browser.screenshot: {why}"));
    let folder = folder.ok_or_else(|| refused("saveTo needs a workspace with a folder".into()))?;
    let target = resolve(&folder, rel, SAVE_TO_EXTENSIONS).map_err(refused)?;
    Ok(Some(Plan {
        folder,
        rel: rel.clone(),
        target,
    }))
}

/// Copies the image `shot` saved in the data folder to `plan`'s target and names it in
/// `shot.saved_to`.
///
/// # Errors
/// A `-32001` answer when the way to the target changed meanwhile, or it could not be written.
pub(crate) async fn save(plan: Plan, shot: &mut Screenshot) -> Result<(), (i64, String)> {
    let source = PathBuf::from(&shot.path);
    let saved = tokio::task::spawn_blocking(move || write(&plan, &source))
        .await
        .map_err(|e| format!("the save stopped: {e}"))
        .and_then(|done| done);
    shot.saved_to = Some(saved.map_err(|why| (REFUSED, format!("browser.screenshot: {why}")))?);
    Ok(())
}

/// Writes the image at `source` to `plan`'s target. The engine took it in the format the name of
/// `saveTo` says (and refused when that was not possible), so no format check is made here.
fn write(plan: &Plan, source: &Path) -> Result<String, String> {
    let Plan {
        folder,
        rel,
        target,
    } = plan;
    let parent = target
        .parent()
        .ok_or("saveTo names no folder to write in")?;
    let unsaved = |e: std::io::Error| format!("could not save {}: {e}", target.display());
    std::fs::create_dir_all(parent).map_err(unsaved)?;
    // A link may have come while the folders were made: the way must lead to the same file.
    if resolve(folder, rel, SAVE_TO_EXTENSIONS).as_ref() != Ok(target) {
        return Err("saveTo changed on the way: it no longer leads to the same file".into());
    }
    let name = target.file_name().ok_or("saveTo names no file")?;
    let mut temp_name = std::ffi::OsString::from(".");
    temp_name.push(name);
    temp_name.push(format!(".{}.tmp", std::process::id()));
    let temp = parent.join(temp_name);
    // Made new, never opened through a link planted at its name; renamed over the target.
    let done = fresh(&temp).and_then(|mut out| {
        std::io::copy(&mut std::fs::File::open(source)?, &mut out)?;
        drop(out);
        std::fs::rename(&temp, target)
    });
    if let Err(e) = done {
        let _ = std::fs::remove_file(&temp);
        return Err(unsaved(e));
    }
    relative_text(folder, target).ok_or_else(|| "the saved file is outside the workspace".into())
}

#[cfg(test)]
#[path = "requests_browser_save_tests.rs"]
mod tests;
