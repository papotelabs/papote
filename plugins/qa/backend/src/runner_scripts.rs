//! The names the scenario form offers in its "Runner script" field. QA has no grant on
//! `.papote/runner`, so it offers a slot, `qa.scripts` (plugin.json `offer.scripts`: `kind: many`,
//! data, no context), and asks its contributors through the core's `slot.call` (only the owner
//! may); the Runner fills it with its handler `scriptNames`, answering `{ names }` from its
//! scripts file. QA never talks to the Runner itself.
//!
//! The view's handler `runnerScripts {}` answers `{ names }`, never an error: a Runner not added,
//! switched off or failing, or an answer of another shape, is no names, and the field stays free
//! text. Another plugin's answer is untrusted: each name is checked as `save_scenario` checks a
//! script (1 to [`NAME_MAX`] characters, one line), kept once ignoring case, at most [`MAX_NAMES`].

use serde_json::{Value, json};
use std::collections::HashSet;

/// The slot's full id: `offer.scripts` in plugin.json.
pub const SLOT: &str = "qa.scripts";
/// The longest name kept, in characters: a scenario's script takes no more.
pub const NAME_MAX: usize = 60;
/// The most names offered: a Runner file holds at most 500 scripts.
pub const MAX_NAMES: usize = 500;

/// The core's `slot.call`: the params as JSON, the answer as JSON, a refusal as its message.
pub trait Slots {
    fn call(&self, params: &Value) -> Result<Value, String>;
}

/// No core to ask (the native tests' default): no contributor answers.
pub struct NoSlots;

impl Slots for NoSlots {
    fn call(&self, _params: &Value) -> Result<Value, String> {
        Err("no core to ask".into())
    }
}

/// Whether `name` may be offered: as `save_scenario` takes a script.
fn fits(name: &str) -> bool {
    let n = name.chars().count();
    (1..=NAME_MAX).contains(&n) && name.trim() == name && !name.chars().any(char::is_control)
}

/// The names of the contributors' `results` (each `{ plugin, result: { names } }`), in their
/// order, each kept once ignoring case; a result of another shape or a name that does not fit
/// is left out.
pub fn names_of(answer: &Value) -> Vec<String> {
    let mut seen = HashSet::new();
    let mut names = Vec::new();
    let results = answer["results"].as_array().map_or(&[][..], Vec::as_slice);
    for list in results
        .iter()
        .filter_map(|r| r["result"]["names"].as_array())
    {
        for name in list.iter().filter_map(Value::as_str).filter(|n| fits(n)) {
            if names.len() == MAX_NAMES {
                return names;
            }
            if seen.insert(name.to_lowercase()) {
                names.push(name.to_owned());
            }
        }
    }
    names
}

/// The handler `runnerScripts {}`: `{ names }`, empty when the slot could not be called.
pub fn runner_scripts(slots: &dyn Slots) -> Value {
    let names = match slots.call(&json!({ "slot": SLOT, "args": {} })) {
        Ok(answer) => names_of(&answer),
        Err(why) => {
            eprintln!("qa: no Runner scripts to offer: {why}");
            Vec::new()
        }
    };
    json!({ "names": names })
}

#[cfg(test)]
#[path = "runner_scripts_tests.rs"]
mod tests;
