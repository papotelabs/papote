//! The findings marked safe, in `.papote/security-allow.json` in the
//! workspace: committed, so the team shares what was judged and why.
//!
//! An entry names one finding by its id, or a file or folder (`fixtures/`) whose findings are all
//! safe, and always says why. A finding marked safe stays in the report, with the reason.

use std::io::ErrorKind;
use std::path::Path;
use std::time::SystemTime;

use serde::{Deserialize, Serialize};

use crate::report::{Acceptance, By, Report, Rule, is_fingerprint};

/// The allowlist, relative to the workspace.
pub const ALLOWLIST: &str = ".papote/security-allow.json";

/// The longest reason kept.
const MAX_REASON: usize = 500;

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Allowlist {
    #[serde(default)]
    pub accepted: Vec<Entry>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Entry {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub path: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub what: Option<String>,
    pub reason: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub by: Option<By>,
    /// When it was marked, `YYYY-MM-DD`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub at: Option<String>,
}

impl Entry {
    fn covers(&self, id: &str, path: &str) -> Option<Rule> {
        match (&self.id, &self.path) {
            (Some(entry_id), _) => (entry_id == id).then_some(Rule::Issue),
            // A path that climbs out of a folder with `..` is not in it, whatever its start says.
            (None, Some(_)) if path.replace('\\', "/").split('/').any(|part| part == "..") => None,
            (None, Some(entry_path)) => {
                let covered = entry_path == path || (entry_path.ends_with('/') && path.starts_with(entry_path.as_str()));
                covered.then_some(Rule::Path)
            }
            (None, None) => None,
        }
    }
}

/// What to mark safe.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Marking {
    pub id: Option<String>,
    pub path: Option<String>,
    pub what: Option<String>,
    pub reason: String,
}

/// What to take back.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Unmarking {
    pub id: Option<String>,
    pub path: Option<String>,
}

/// The allowlist and its file's name, as the `allowlist` tool answers them.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Listing {
    pub file: &'static str,
    pub accepted: Vec<Entry>,
}

/// The largest allowlist read: the file is the repository's, and read on every scan.
pub const MAX_ALLOWLIST_BYTES: u64 = 1024 * 1024;

fn read_file(root: &Path, name: &str) -> Result<Option<Allowlist>, String> {
    let path = root.join(name);
    if let Ok(meta) = std::fs::metadata(&path)
        && meta.len() > MAX_ALLOWLIST_BYTES
    {
        return Err(format!("{name} is larger than 1 MiB, so it was not read: no finding is marked safe by it until it is smaller"));
    }
    match std::fs::read_to_string(path) {
        Ok(text) => serde_json::from_str(&text).map(Some).map_err(|error| format!("{name} is not a valid allowlist, so it was left as it is: {error}")),
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(None),
        Err(error) => Err(format!("{name} could not be read: {error}")),
    }
}

/// Papote's allowlist; an empty one when there is no file.
pub fn read(root: &Path) -> Result<Allowlist, String> {
    Ok(read_file(root, ALLOWLIST)?.unwrap_or_default())
}

/// The allowlist with its file's name.
pub fn listing(root: &Path) -> Result<Listing, String> {
    Ok(Listing { file: ALLOWLIST, accepted: read(root)?.accepted })
}

/// Marks the findings the allowlist covers; a file that cannot be read is a note.
pub fn apply(root: &Path, report: &mut Report) {
    let list = match read_file(root, ALLOWLIST) {
        Ok(list) => list.unwrap_or_default(),
        Err(note) => {
            report.notes.push(note);
            return;
        }
    };
    for issue in &mut report.findings {
        if issue.accepted.is_some() {
            continue;
        }
        // An entry for the finding before one for its folder.
        let covering = [Rule::Issue, Rule::Path]
            .into_iter()
            .find_map(|wanted| list.accepted.iter().find_map(|entry| (entry.covers(&issue.id, &issue.path) == Some(wanted)).then_some((wanted, entry))));
        if let Some((rule, entry)) = covering {
            issue.accepted = Some(Acceptance {
                rule,
                reason: entry.reason.clone(),
                // The file's `by` is only its own claim: shown as "recorded in the file", never as
                // the person's, and it grants nothing.
                by: entry.by.map(|_| By::File),
                at: entry.at.clone(),
                path: (rule == Rule::Path).then(|| entry.path.clone()).flatten(),
            });
        }
    }
}

/// Adds the entry, replacing one for the same finding or path; answers the allowlist.
pub fn allow(root: &Path, marking: Marking, by: By) -> Result<Listing, String> {
    let reason = marking.reason.trim().to_owned();
    if reason.is_empty() {
        return Err("a finding is marked safe with a reason; none was given".to_owned());
    }
    if reason.chars().count() > MAX_REASON {
        return Err(format!("the reason is longer than {MAX_REASON} characters"));
    }
    let id = marking.id.map(|id| id.trim().to_owned());
    let path = marking.path.map(|path| path.trim().replace('\\', "/"));
    if let Some(id) = &id
        && !is_fingerprint(id)
    {
        return Err(format!("{id} is not a finding's id: ids are 16 hex digits, as `scan` gives them"));
    }
    if let Some(path) = &path
        && (path.is_empty() || path.starts_with('/') || path.split('/').any(|part| part == ".."))
    {
        return Err(format!("{path:?} cannot name a file or folder of the repository"));
    }
    if id.is_none() && path.is_none() {
        return Err("name the finding's id, or the file or folder whose findings are safe".to_owned());
    }
    let entry =
        Entry { id, path, what: marking.what.map(|what| what.trim().to_owned()).filter(|what| !what.is_empty()), reason, by: Some(by), at: Some(today()) };
    change(root, |list| {
        list.accepted.retain(|kept| !same_target(kept, &entry.id, &entry.path));
        list.accepted.push(entry);
        Ok(())
    })?;
    listing(root)
}

/// Removes the entry for the finding or the path named; answers the allowlist.
pub fn revoke(root: &Path, unmarking: Unmarking) -> Result<Listing, String> {
    let id = unmarking.id.map(|id| id.trim().to_owned());
    let path = unmarking.path.map(|path| path.trim().replace('\\', "/"));
    let named = id.clone().or_else(|| path.clone()).ok_or_else(|| "name the finding's id, or the path marked safe".to_owned())?;
    change(root, |list| {
        let before = list.accepted.len();
        list.accepted.retain(|kept| !same_target(kept, &id, &path));
        if list.accepted.len() == before {
            return Err(format!("{named} is not marked safe"));
        }
        Ok(())
    })?;
    listing(root)
}

fn same_target(entry: &Entry, id: &Option<String>, path: &Option<String>) -> bool {
    match id {
        Some(id) => entry.id.as_ref() == Some(id),
        None => entry.id.is_none() && entry.path == *path,
    }
}

/// Reads the allowlist, lets `edit` change it, and writes it back through a file renamed over it.
/// A malformed file is left as it is.
fn change(root: &Path, edit: impl FnOnce(&mut Allowlist) -> Result<(), String>) -> Result<(), String> {
    let mut list = read(root)?;
    edit(&mut list)?;
    let mut text = serde_json::to_string_pretty(&list).map_err(|error| error.to_string())?;
    text.push('\n');
    crate::store::write_atomic(&root.join(ALLOWLIST), text.as_bytes()).map_err(|error| format!("{ALLOWLIST} could not be written: {error}"))
}

/// Today's date in UTC, `YYYY-MM-DD`.
fn today() -> String {
    let seconds = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).map_or(0, |since| since.as_secs());
    let (year, month, day) = civil_date(i64::try_from(seconds / 86_400).unwrap_or(0));
    format!("{year:04}-{month:02}-{day:02}")
}

/// The proleptic Gregorian date `days` after 1970-01-01 (Howard Hinnant's `civil_from_days`).
pub fn civil_date(days: i64) -> (i64, u32, u32) {
    let shifted = days + 719_468;
    let era = shifted.div_euclid(146_097);
    let day_of_era = shifted.rem_euclid(146_097);
    let year_of_era = (day_of_era - day_of_era / 1460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let month_index = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * month_index + 2) / 5 + 1;
    let month = if month_index < 10 { month_index + 3 } else { month_index - 9 };
    let year = year_of_era + era * 400 + i64::from(month <= 2);
    (year, u32::try_from(month).unwrap_or(1), u32::try_from(day).unwrap_or(1))
}
