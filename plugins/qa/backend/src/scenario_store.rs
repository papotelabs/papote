//! The scenario files, `.papote/qa/scenarios/<id>.md`, read and written by [`Store`]. The
//! list never fails for one bad file: a file that cannot be read is a problem of the list, and is
//! left as it is.

use crate::scenario::{Scenario, check_id};
use crate::store::{Store, shown, write_atomic};
use serde_json::{Value, json};
use std::fs;
use std::io::ErrorKind;
use std::path::PathBuf;

const FOLDER: &str = "scenarios";
const EXTENSION: &str = ".md";

impl Store {
    fn scenario_file(&self, id: &str) -> Result<(PathBuf, String), String> {
        check_id(id)?;
        let name = format!("{id}{EXTENSION}");
        Ok((self.dir.join(FOLDER).join(&name), shown(&[FOLDER, &name])))
    }

    /// Every scenario by name, and the files that could not be read as `{ file, problem }`.
    pub fn scenarios(&self) -> Result<(Vec<Scenario>, Vec<Value>), String> {
        let folder = self.dir.join(FOLDER);
        let entries = match fs::read_dir(&folder) {
            Ok(entries) => entries,
            Err(e) if e.kind() == ErrorKind::NotFound => return Ok((Vec::new(), Vec::new())),
            Err(e) => return Err(format!("Could not read {}: {e}.", shown(&[FOLDER]))),
        };
        let (mut scenarios, mut problems) = (Vec::new(), Vec::new());
        for entry in entries.flatten() {
            let file = entry.file_name().to_string_lossy().into_owned();
            let Some(id) = file.strip_suffix(EXTENSION) else {
                continue;
            };
            if entry.file_type().is_ok_and(|t| t.is_dir()) {
                continue;
            }
            let shown = shown(&[FOLDER, &file]);
            let read = check_id(id)
                .map_err(|_| {
                    "The file's name is not a scenario id: use lower case letters, digits and `-`."
                        .to_owned()
                })
                .and_then(|()| {
                    fs::read_to_string(entry.path())
                        .map_err(|e| format!("The file could not be read: {e}."))
                })
                .and_then(|text| {
                    Scenario::parse(id, &text).map_err(|why| format!("The file {why}."))
                });
            match read {
                Ok(scenario) => scenarios.push(scenario),
                Err(problem) => problems.push(json!({ "file": shown, "problem": problem })),
            }
        }
        scenarios.sort_by_cached_key(|s| (s.name.to_lowercase(), s.id.clone()));
        problems.sort_by_key(|p| p["file"].as_str().map(str::to_owned));
        Ok((scenarios, problems))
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
