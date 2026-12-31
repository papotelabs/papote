//! The scenario files, `.papote/qa/scenarios/<id>.md` (the id may hold folders, see
//! [`crate::scenario_dirs`]), read and written by [`Store`]: the main checkout's, or a worktree's
//! ([`crate::worktree`]), each naming its own folder in messages ([`Store::shown`]). The list never
//! fails for one bad file: a file that cannot be read is a problem of the list, and is left as it is.

use crate::scenario::{Scenario, check_id};
use crate::scenario_dirs::{FOLDER, MAX_DEPTH, check_dir, check_scenario_id, dir_of, join_id};
use crate::store::{Store, write_atomic};
use serde_json::{Value, json};
use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

const EXTENSION: &str = ".md";

/// What [`Store::scenarios`] found.
#[derive(Debug, Default)]
pub struct Listing {
    /// By folder, then name.
    pub scenarios: Vec<Scenario>,
    /// The files and folders that could not be read, as `{ file, problem }`.
    pub problems: Vec<Value>,
    /// Every folder under `scenarios/` (`a`, `a/b`), the empty ones too, sorted.
    pub dirs: Vec<String>,
}

impl Listing {
    /// Sorts the scenarios by folder then name, the problems by file and the folders.
    pub(crate) fn sort(&mut self) {
        self.scenarios.sort_by_cached_key(|s| {
            (
                dir_of(&s.id).to_owned(),
                s.name.to_lowercase(),
                s.id.clone(),
            )
        });
        self.problems
            .sort_by_key(|p| p["file"].as_str().map(str::to_owned));
        self.dirs.sort();
        self.dirs.dedup();
    }
}

fn problem(shown: &str, why: &str) -> Value {
    json!({ "file": shown, "problem": why })
}

impl Store {
    fn scenario_file(&self, id: &str) -> Result<(PathBuf, String), String> {
        check_scenario_id(id)?;
        let name = format!("{id}{EXTENSION}");
        Ok((
            self.dir.join(FOLDER).join(&name),
            self.shown(&[FOLDER, &name]),
        ))
    }

    /// The scenario `id`'s file, relative to the workspace folder.
    pub(crate) fn scenario_shown(&self, id: &str) -> Result<String, String> {
        self.scenario_file(id).map(|(_, shown)| shown)
    }

    /// Every scenario in every folder, and what could not be read. Links are skipped.
    pub fn scenarios(&self) -> Result<Listing, String> {
        let mut found = Listing::default();
        let top = self.dir.join(FOLDER);
        match fs::read_dir(&top) {
            Ok(_) => self.walk(&top, "", &mut found),
            Err(e) if e.kind() == ErrorKind::NotFound => return Ok(found),
            Err(e) => return Err(format!("Could not read {}: {e}.", self.shown(&[FOLDER]))),
        }
        found.sort();
        Ok(found)
    }

    /// Reads folder `path` (`rel` under `scenarios/`, `""` at the top) and the ones in it.
    fn walk(&self, path: &Path, rel: &str, found: &mut Listing) {
        let Ok(entries) = fs::read_dir(path) else {
            let why = "The folder could not be read.";
            found
                .problems
                .push(problem(&self.shown(&[FOLDER, rel]), why));
            return;
        };
        for entry in entries.flatten() {
            let file = entry.file_name().to_string_lossy().into_owned();
            let Ok(kind) = entry.file_type() else {
                continue;
            };
            let here = if rel.is_empty() {
                file.clone()
            } else {
                format!("{rel}/{file}")
            };
            if kind.is_symlink() {
                continue;
            }
            if kind.is_dir() {
                self.walk_folder(&entry.path(), &here, found);
            } else if let Some(name) = file.strip_suffix(EXTENSION) {
                self.read_scenario_file(&entry.path(), rel, name, found);
            }
        }
    }

    fn walk_folder(&self, path: &Path, here: &str, found: &mut Listing) {
        let shown = self.shown(&[FOLDER, here]);
        if check_dir(here).is_err() {
            let why = if here.split('/').count() >= MAX_DEPTH {
                "The folder is too deep: a scenario's id has at most 8 parts, its name included."
            } else {
                "The folder's name is not valid: use lower case letters, digits and `-`."
            };
            found.problems.push(problem(&shown, why));
            return;
        }
        found.dirs.push(here.to_owned());
        self.walk(path, here, found);
    }

    fn read_scenario_file(&self, path: &Path, dir: &str, name: &str, found: &mut Listing) {
        let shown = self.shown(&[
            FOLDER,
            &if dir.is_empty() {
                format!("{name}{EXTENSION}")
            } else {
                format!("{dir}/{name}{EXTENSION}")
            },
        ]);
        let read = check_id(name)
            .map_err(|_| {
                "The file's name is not a scenario id: use lower case letters, digits and `-`."
                    .to_owned()
            })
            .and_then(|()| join_id(dir, name))
            .and_then(|id| {
                fs::read_to_string(path)
                    .map_err(|e| format!("The file could not be read: {e}."))
                    .map(|text| (id, text))
            })
            .and_then(|(id, text)| {
                Scenario::parse(&id, &text).map_err(|why| format!("The file {why}."))
            });
        match read {
            Ok(scenario) => found.scenarios.push(scenario),
            Err(why) => found.problems.push(problem(&shown, &why)),
        }
    }

    /// The scenario `id`; `None` while its file does not exist. A file that cannot be read is an
    /// error naming it.
    pub fn scenario(&self, id: &str) -> Result<Option<Scenario>, String> {
        let (path, shown) = self.scenario_file(id)?;
        let Some(text) = Self::read(&path, &shown)? else {
            return Ok(None);
        };
        Scenario::parse(id, &text)
            .map(Some)
            .map_err(|why| format!("{shown} {why}."))
    }

    /// Whether the file of scenario `id` exists, whatever it holds.
    pub fn scenario_exists(&self, id: &str) -> Result<bool, String> {
        let (path, _) = self.scenario_file(id)?;
        Ok(path.exists())
    }

    /// Writes the scenario's file, over the one it replaces.
    pub fn save_scenario(&self, scenario: &Scenario) -> Result<(), String> {
        let (path, shown) = self.scenario_file(&scenario.id)?;
        write_atomic(&path, &shown, &scenario.render())
    }

    /// Deletes the file of scenario `id`; nothing when it is gone already.
    pub fn remove_scenario(&self, id: &str) -> Result<(), String> {
        let (path, shown) = self.scenario_file(id)?;
        match fs::remove_file(&path) {
            Err(e) if e.kind() != ErrorKind::NotFound => {
                Err(format!("Could not delete {shown}: {e}."))
            }
            _ => Ok(()),
        }
    }
}
