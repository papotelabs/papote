//! One script as the Runner's views read it ([`listed`]): the tab's list, the `allow` card's data
//! and its `script` handler ([`crate::plugin`], `plugin_allow.rs`).

use super::{in_worktree, is_live, is_of};
use crate::approval::{Records, State, digest};
use crate::file::{Entry, entry_name};
use crate::script::{Script, key_of};
use serde_json::{Value, json};

/// One entry for the tab: a valid script `{ name, command, line, program, args, cwd, env,
/// worktree, digest, approval: allowed | needs-ok, allowed?, savedBy?, allowedBy?, run,
/// worktreeRuns }`, `allowed` the script as last approved when it changed since (with its
/// `program` and `args` as the core would get them, for **Allow** to show each word), `savedBy`
/// `{ by: "agent", conversation, title, at }` when an agent's `save_script` wrote this very line,
/// `allowedBy` the same shape when an agent's `allow_script` allowed it as it is, `declined: true`
/// while it needs the OK and the person declined this very line on the card; an invalid one
/// `{ name, raw, approval: invalid, problem, run, worktreeRuns }`. `run` is its live run in the
/// workspace folder, else its latest there, else null; `worktreeRuns` its live runs in agents'
/// own folders, oldest first. `records` is [`crate::approval::Approvals::records`], read once
/// for the whole list.
pub fn listed(entry: &Entry, records: &Records, runs: &[Value]) -> Value {
    let name = entry_name(&entry.raw);
    let key = name.map(key_of);
    let mine: Vec<&Value> = runs.iter().filter(|r| key.as_ref().is_some_and(|k| is_of(r, k))).collect();
    let run = mine.iter().filter(|r| !in_worktree(r)).max_by_key(|r| (is_live(r), r["startedAt"].as_u64().unwrap_or(0))).map(|r| (*r).clone());
    let mut elsewhere: Vec<Value> = mine.iter().filter(|r| in_worktree(r) && is_live(r)).map(|r| (*r).clone()).collect();
    elsewhere.sort_by_key(|r| r["startedAt"].as_u64().unwrap_or(0));
    let Ok(s) = &entry.script else {
        return json!({ "name": name, "raw": entry.raw, "approval": "invalid", "problem": entry.script.as_ref().err(), "run": run, "worktreeRuns": elsewhere });
    };
    let d = digest(s);
    let mut v = json!({
        "name": s.name, "command": entry.raw["command"], "line": s.line(), "program": s.argv[0], "args": s.argv[1..],
        "cwd": s.cwd, "env": s.env, "worktree": s.worktree, "digest": d, "run": run, "worktreeRuns": elsewhere,
    });
    match records.state(s, &d) {
        State::Allowed => {
            v["approval"] = json!("allowed");
            if let Some(by) = records.allowed_by(s, &d) {
                v["allowedBy"] = by;
            }
        }
        State::NeedsOk { allowed } => {
            v["approval"] = json!("needs-ok");
            v["allowed"] = allowed.map_or(Value::Null, with_words);
            v["savedBy"] = records.saved_by(s, &d).unwrap_or(Value::Null);
            if records.declined(s, &d) {
                v["declined"] = json!(true);
            }
        }
    }
    v
}

/// A script as recorded `{ name, command, cwd?, env? }`, with its `program` and `args` when it
/// still reads as a script (a record made before a check was added may not).
fn with_words(mut approved: Value) -> Value {
    if let Ok(s) = Script::from_value(&approved) {
        approved["program"] = json!(s.argv[0]);
        approved["args"] = json!(s.argv[1..]);
    }
    approved
}
