//! What a change to the file asks of the output files (wiki: Automated notes › Settings of an
//! automated note), found by comparing the file before and after it ([`plan`]), whoever made the
//! change (the view's save, a tool):
//! - **A Note made automated:** its hand-written text is moved to this computer's output file and
//!   taken out of its config in the same save, so the shared file keeps no text that runs would
//!   leave stale. The text is the one saved with the automation, else the one the note had.
//! - **A Note made manual again:** this computer's last output becomes its `config.text` (none, or
//!   an unreadable one: the note is empty) and the output file is deleted.
//! - **A panel removed:** its output file is deleted.
//!
//! A `text` saved beside an automation that was already there is left as it is: kept, not shown.

use crate::model::{Book, NOTE, OWN, Panel};
use crate::ops::{self, Limits};
use crate::outputs::{self, Kept, Outputs};
use serde_json::{Value, json};
use std::collections::{HashMap, HashSet};

/// What to do to the output files around the save: `write` before it (a text that could not be
/// kept must not be lost from the shared file), `remove` after it.
#[derive(Debug, Default, PartialEq)]
pub struct Effects {
    /// `(panel, text)`: the hand-written text of a note made automated.
    pub write: Vec<(String, String)>,
    /// The panels whose output file goes, sorted.
    pub remove: Vec<String>,
}

fn note_text(p: &Panel) -> Option<&str> {
    if p.is(OWN, NOTE) {
        p.config.get("text").and_then(Value::as_str)
    } else {
        None
    }
}

/// Compares `before` and `after`, changes `after` as the switches ask and answers what to do to
/// the output files. `Err` is one sentence: the change is then not saved.
pub fn plan(before: &Book, after: &mut Book, outputs: &Outputs, limits: &Limits) -> Result<Effects, String> {
    let old: HashMap<&str, &Panel> = before.dashboards.iter().flat_map(|d| &d.panels).map(|p| (p.id.as_str(), p)).collect();
    let mut effects = Effects::default();
    let mut still = HashSet::new();
    for p in after.dashboards.iter_mut().flat_map(|d| &mut d.panels) {
        still.insert(p.id.clone());
        let was = old.get(p.id.as_str()).copied();
        let was_automated = was.is_some_and(|q| q.automation().is_some());
        match (was_automated, p.automation().is_some()) {
            (false, true) => {
                let saved = match p.config.remove("text") {
                    Some(Value::String(s)) => Some(s),
                    _ => None,
                };
                let text = saved.or_else(|| was.and_then(note_text).map(str::to_owned)).unwrap_or_default();
                if text.trim().is_empty() {
                    continue;
                }
                if let Some(why) = outputs::too_large(&text, limits.max_output_kb) {
                    return Err(format!(
                        "{why}: the text of {} cannot be kept as its output on this computer (setting “Largest output of an automated note”). Shorten it first; nothing is saved.",
                        p.title
                    ));
                }
                effects.write.push((p.id.clone(), text));
            }
            (true, false) => {
                if p.is(OWN, NOTE) {
                    // Read up to the largest output ever stored, not the current limit: an
                    // output written under a higher one still becomes the text, if the config
                    // holds it.
                    match outputs.read(&p.id, outputs::MAX_OUTPUT_KB) {
                        Kept::Read(output) => {
                            p.config.insert("text".into(), json!(output.text));
                            ops::check_config(&p.config, limits)
                                .map_err(|e| format!("{e} The last output of {} is too long to become its text: it stays automated.", p.title))?;
                        }
                        Kept::Missing | Kept::Unreadable(_) => {
                            p.config.remove("text");
                        }
                    }
                }
                effects.remove.push(p.id.clone());
            }
            _ => {}
        }
    }
    effects.remove.extend(old.keys().filter(|id| !still.contains(**id)).map(|id| (*id).to_owned()));
    effects.remove.sort_unstable();
    Ok(effects)
}

#[cfg(test)]
mod tests;
