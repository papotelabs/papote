//! Scenarios in folders: `.papote/qa/scenarios/auth/login/sign-in.md` is the scenario
//! `auth/login/sign-in`. An id is its folders and its name, `/`-separated, at most [`MAX_DEPTH`]
//! parts; a folder is at most `MAX_DEPTH - 1` parts, so it can hold a scenario. Every part passes
//! [`check_id`], which keeps `..`, `\`, `:`, a leading `/` and an empty part out: only an id or a
//! folder checked here is ever made a path. The folders are created, renamed and deleted by the
//! [`Store`] methods below; a symlink or junction is never followed.

use crate::scenario::check_id;
use crate::store::{Store, shown};
use std::fs;
use std::io::ErrorKind;
use std::path::PathBuf;

pub(crate) const FOLDER: &str = "scenarios";
/// The most parts an id holds; a folder holds one part less.
pub const MAX_DEPTH: usize = 8;

fn check_parts(what: &str, text: &str, most: usize) -> Result<(), String> {
    let parts: Vec<&str> = text.split('/').collect();
    if parts.len() > most {
        return Err(format!(
            "{text:?} is not {what}: it has {} parts, at most {most} are allowed.",
            parts.len()
        ));
    }
    parts.iter().try_for_each(|p| {
        check_id(p).map_err(|_| {
            format!(
                "{text:?} is not {what}: each part, separated by `/`, is lower case letters, digits and `-`."
            )
        })
    })
}

/// A folder: `""` (the top) or `a/b`, each part a valid id part, at most `MAX_DEPTH - 1` parts.
pub fn check_dir(dir: &str) -> Result<(), String> {
    if dir.is_empty() {
        return Ok(());
    }
    check_parts("a scenario folder", dir, MAX_DEPTH - 1)
}

/// A scenario id: `name` or `a/b/name`, at most [`MAX_DEPTH`] parts.
pub fn check_scenario_id(id: &str) -> Result<(), String> {
    check_parts("a scenario id", id, MAX_DEPTH)
}

/// The folder of `id`: `""` at the top.
pub fn dir_of(id: &str) -> &str {
    id.rsplit_once('/').map_or("", |(dir, _)| dir)
}

/// The last part of `id`, its file's name without `.md`.
pub fn name_of(id: &str) -> &str {
    id.rsplit_once('/').map_or(id, |(_, name)| name)
}

/// The id of scenario `name` in folder `dir`, checked as a whole.
pub fn join_id(dir: &str, name: &str) -> Result<String, String> {
    let id = if dir.is_empty() {
        name.to_owned()
    } else {
        format!("{dir}/{name}")
    };
    check_scenario_id(&id)?;
    Ok(id)
}

/// Whether `inner` is `outer` or inside it.
pub fn is_within(inner: &str, outer: &str) -> bool {
    inner == outer
        || inner
            .strip_prefix(outer)
            .is_some_and(|r| r.starts_with('/'))
}

fn levels_below(path: &std::path::Path) -> usize {
    let Ok(entries) = fs::read_dir(path) else {
        return 0;
    };
    entries
        .flatten()
        .filter(|e| e.file_type().is_ok_and(|t| t.is_dir()))
        .map(|e| 1 + levels_below(&e.path()))
        .max()
        .unwrap_or(0)
}

impl Store {
    fn dir_file(&self, dir: &str) -> Result<(PathBuf, String), String> {
        if dir.is_empty() {
            return Err("A folder needs a name.".into());
        }
        check_dir(dir)?;
        Ok((self.dir.join(FOLDER).join(dir), shown(&[FOLDER, dir])))
    }

    /// Whether the folder `dir` exists (a link does not count).
    pub fn scenario_dir_exists(&self, dir: &str) -> Result<bool, String> {
        let (path, _) = self.dir_file(dir)?;
        Ok(fs::symlink_metadata(path).is_ok_and(|m| m.is_dir()))
    }

    /// Creates the folder `dir` and the ones above it. Fails when `dir` exists, as a folder or a
    /// file.
    pub fn create_scenario_dir(&self, dir: &str) -> Result<(), String> {
        let (path, shown) = self.dir_file(dir)?;
        if fs::symlink_metadata(&path).is_ok() {
            return Err(format!("{shown} exists already."));
        }
        fs::create_dir_all(&path).map_err(|e| format!("Could not create {shown}: {e}."))
    }

    /// Moves the folder `from`, with everything in it, to `to` (which must not exist, and must not
    /// be inside `from`). Fails when what is in `from` would go deeper than [`MAX_DEPTH`].
    pub fn rename_scenario_dir(&self, from: &str, to: &str) -> Result<(), String> {
        let ((from_path, from_shown), (to_path, to_shown)) =
            (self.dir_file(from)?, self.dir_file(to)?);
        if !self.scenario_dir_exists(from)? {
            return Err(format!("{from_shown} does not exist."));
        }
        if is_within(to, from) {
            return Err(format!("{from_shown} cannot go into itself ({to_shown})."));
        }
        if fs::symlink_metadata(&to_path).is_ok() {
            return Err(format!("{to_shown} exists already."));
        }
        let depth = to.split('/').count() + levels_below(&from_path);
        if depth > MAX_DEPTH - 1 {
            return Err(format!(
                "{to_shown} would put the folders of {from_shown} {depth} deep: at most {} are allowed.",
                MAX_DEPTH - 1
            ));
        }
        if let Some(parent) = to_path.parent() {
            fs::create_dir_all(parent).map_err(|e| format!("Could not create folder: {e}."))?;
        }
        fs::rename(&from_path, &to_path)
            .map_err(|e| format!("Could not rename {from_shown} to {to_shown}: {e}."))
    }

    /// Deletes the folder `dir` when nothing is in it; otherwise refuses, saying what is.
    pub fn delete_scenario_dir(&self, dir: &str) -> Result<(), String> {
        let (path, shown) = self.dir_file(dir)?;
        if !self.scenario_dir_exists(dir)? {
            return Err(format!("{shown} does not exist."));
        }
        let held = match fs::read_dir(&path) {
            Ok(entries) => entries.count(),
            Err(e) if e.kind() == ErrorKind::NotFound => 0,
            Err(e) => return Err(format!("Could not read {shown}: {e}.")),
        };
        if held > 0 {
            return Err(format!(
                "{shown} is not empty (it holds {held} item{}): move or delete what is in it first.",
                if held == 1 { "" } else { "s" }
            ));
        }
        fs::remove_dir(&path).map_err(|e| format!("Could not delete {shown}: {e}."))
    }
}

#[cfg(test)]
#[path = "scenario_dirs_tests.rs"]
mod tests;
