//! The component behind the two plugins the host's and the server's tests run
//! (`tests/lab-plugins/roller` and `tests/lab-plugins/facer`): one build, told apart by
//! `PAPOTE_PLUGIN`, the id the runner gives each process.
//!
//! `roller` has two tools (`roll_dice`, `probe_sandbox`, whose result carries a `dice` card), the
//! handlers `status` (the rolls counted so far), `roll` and `history`, and tells its views and its
//! status item after each roll. Its rolls are kept in `/data/rolls.jsonl`, so a restart counts
//! them still. `facer` has no tool and one handler, `face`, which fills the slot `roller.face`.
//!
//! The protocol is written by hand, as in `papote-plugin-runner/test-plugin`: no SDK, so the
//! build depends on nothing of the repository but the WIT.

use serde_json::{Value, json};
use std::io::Write;

wit_bindgen::generate!({ path: "../../papote-plugin-runner/wit", world: "plugin" });

use exports::papote::plugin::rpc::Guest;
use papote::plugin::host;

/// The rolls, one JSON line each, in the data folder.
const JOURNAL: &str = "/data/rolls.jsonl";
/// The workspace folder and the data folder, by the names the runner gives them in the component.
const WORKSPACE: &str = "/workspace";
const PROBE_FILE: &str = "papote-lab-probe.txt";
/// The six faces of a die.
const D6: [&str; 6] = ["⚀", "⚁", "⚂", "⚃", "⚄", "⚅"];

struct Lab;

impl Guest for Lab {
    fn handle(message: String) -> Option<String> {
        let request: Value = serde_json::from_str(&message).ok()?;
        // A notification (`notifications/initialized`, a timer) has no id and no answer.
        let id = request.get("id").cloned()?;
        let params = &request["params"];
        let roller = std::env::var("PAPOTE_PLUGIN").is_ok_and(|p| p == "roller");
        let answer = match request["method"].as_str().unwrap_or_default() {
            "initialize" => Ok(json!({
                "protocolVersion": "2025-06-18",
                "serverInfo": { "name": "lab", "version": "0.0.0" },
                "capabilities": { "tools": {} },
            })),
            "tools/list" => Ok(json!({ "tools": if roller { tools() } else { json!([]) } })),
            "tools/call" if roller => Ok(call(params)),
            "status" if roller => Ok(status(count())),
            "history" if roller => Ok(history()),
            "roll" if roller => roll(params)
                .map(|r| r.to_json())
                .map_err(|e| (-32602, e)),
            "face" if !roller => faces(&params["args"]).map_err(|e| (-32602, e)),
            other => Err((-32601, format!("no method {other}"))),
        };
        Some(
            match answer {
                Ok(result) => json!({ "jsonrpc": "2.0", "id": id, "result": result }),
                Err((code, message)) => json!({ "jsonrpc": "2.0", "id": id,
                    "error": { "code": code, "message": message } }),
            }
            .to_string(),
        )
    }
}

fn tools() -> Value {
    json!([
        { "name": "roll_dice", "description": "Rolls dice and shows the result as a card.",
          "inputSchema": { "type": "object", "properties": {
              "count": { "type": "integer", "minimum": 1, "maximum": 10 },
              "sides": { "type": "integer", "minimum": 2, "maximum": 100 } } } },
        { "name": "probe_sandbox", "description": "Tries one file access in the sandbox.",
          "inputSchema": { "type": "object", "properties": {
              "what": { "type": "string",
                        "enum": ["read-workspace", "write-workspace", "leave-sandbox"] } },
              "required": ["what"] } },
    ])
}

fn text(t: impl Into<String>, is_error: bool) -> Value {
    json!({ "content": [{ "type": "text", "text": t.into() }], "isError": is_error })
}

/// `tools/call`.
fn call(params: &Value) -> Value {
    let args = &params["arguments"];
    match params["name"].as_str().unwrap_or_default() {
        "roll_dice" => match roll(args) {
            Ok(r) => {
                let mut out = text(
                    format!("Rolled {}d{}: {} (total {}).", r.count, r.sides, r.list(), r.total),
                    false,
                );
                out["_meta"] = json!({ "papote/card": { "kind": "dice", "data": r.to_json(),
                    "fallback": format!("Dice {}d{}: {} = {}", r.count, r.sides, r.list(), r.total) } });
                out
            }
            Err(e) => text(e, true),
        },
        "probe_sandbox" => text(probe(args["what"].as_str().unwrap_or_default()), false),
        other => text(format!("Unknown tool {other}."), true),
    }
}

struct Roll {
    count: u64,
    sides: u64,
    rolls: Vec<u64>,
    total: u64,
}

impl Roll {
    fn to_json(&self) -> Value {
        json!({ "count": self.count, "sides": self.sides, "rolls": self.rolls, "total": self.total })
    }

    /// `3, 5`.
    fn list(&self) -> String {
        self.rolls.iter().map(u64::to_string).collect::<Vec<_>>().join(", ")
    }
}

/// An optional whole number of `args[key]` within `range`.
fn whole(args: &Value, key: &str, range: std::ops::RangeInclusive<u64>, default: u64) -> Result<u64, String> {
    match &args[key] {
        Value::Null => Ok(default),
        v => v.as_u64().filter(|n| range.contains(n)).ok_or_else(|| {
            format!("{key} must be a whole number from {} to {}", range.start(), range.end())
        }),
    }
}

/// Rolls `{ count?, sides? }` (1 to 10 dice of 2 to 100 sides, 1d6 by default), records the roll
/// and tells the status bar and the views.
fn roll(args: &Value) -> Result<Roll, String> {
    let count = whole(args, "count", 1..=10, 1)?;
    let sides = whole(args, "sides", 2..=100, 6)?;
    // A xorshift seeded by the clock: the tests check the shape of a roll, never its values.
    let mut state = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(1, |d| d.as_nanos() as u64)
        | 1;
    let rolls: Vec<u64> = (0..count)
        .map(|_| {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            1 + state % sides
        })
        .collect();
    let total = rolls.iter().sum();
    let r = Roll { count, sides, rolls, total };
    if let Err(e) = append(&r) {
        eprintln!("lab: could not record the roll: {e}");
    }
    notify("status.changed", json!({ "id": "rolls", "value": status(count_of(&lines())) }));
    notify("view.event", json!({ "name": "rolled", "data": history() }));
    Ok(r)
}

fn notify(method: &str, params: Value) {
    host::notify(&json!({ "jsonrpc": "2.0", "method": method, "params": params }).to_string());
}

fn append(r: &Roll) -> std::io::Result<()> {
    let mut file = std::fs::OpenOptions::new().create(true).append(true).open(JOURNAL)?;
    writeln!(file, "{}", r.to_json())
}

/// The journal's lines; none when it is not there yet.
fn lines() -> Vec<Value> {
    std::fs::read_to_string(JOURNAL)
        .unwrap_or_default()
        .lines()
        .filter_map(|l| serde_json::from_str(l).ok())
        .collect()
}

fn count_of(lines: &[Value]) -> usize {
    lines.len()
}

fn count() -> usize {
    count_of(&lines())
}

/// The status item: English only, as the host tests read it.
fn status(n: usize) -> Value {
    json!({ "text": if n == 1 { "1 roll".to_owned() } else { format!("{n} rolls") }, "icon": "dices" })
}

/// How many rolls, and the last five, newest first.
fn history() -> Value {
    let lines = lines();
    let recent: Vec<&Value> = lines.iter().rev().take(5).collect();
    json!({ "count": lines.len(), "recent": recent })
}

/// One file access, to see what the sandbox allows: a read of the workspace folder, and two
/// writes it refuses.
fn probe(what: &str) -> String {
    match what {
        "read-workspace" => match std::fs::read_dir(WORKSPACE) {
            Ok(entries) => {
                let mut names: Vec<String> = entries
                    .filter_map(Result::ok)
                    .map(|e| e.file_name().to_string_lossy().into_owned())
                    .collect();
                names.sort();
                format!("Allowed: read {WORKSPACE}, {} entries ({}).", names.len(), names.join(", "))
            }
            Err(e) => format!("Could not read {WORKSPACE}: {e}."),
        },
        "write-workspace" | "leave-sandbox" => {
            let file = if what == "write-workspace" {
                format!("{WORKSPACE}/{PROBE_FILE}")
            } else {
                format!("/data/../{PROBE_FILE}")
            };
            match std::fs::OpenOptions::new().write(true).create_new(true).open(&file) {
                Ok(f) => {
                    drop(f);
                    let _ = std::fs::remove_file(&file);
                    format!("Not refused: {file} could be written (and was removed).")
                }
                Err(e) => format!("Refused, as expected: writing {file}: {e}."),
            }
        }
        _ => "what must be one of read-workspace, write-workspace, leave-sandbox".to_owned(),
    }
}

/// `face`: reads `{ values, sides }` and answers `{ faces }`, one entry per value, `null` where
/// it has no picture (only a d6 has faces).
fn faces(args: &Value) -> Result<Value, String> {
    let sides = args["sides"].as_i64().ok_or("sides must be a whole number")?;
    let values = args["values"].as_array().ok_or("values must be a list")?;
    let faces = values
        .iter()
        .map(|v| {
            let v = v.as_i64().ok_or("each value must be a whole number")?;
            let face = (sides == 6)
                .then(|| v.checked_sub(1).and_then(|i| usize::try_from(i).ok()))
                .flatten()
                .and_then(|i| D6.get(i));
            Ok(face)
        })
        .collect::<Result<Vec<_>, &str>>()?;
    Ok(json!({ "faces": faces }))
}

export!(Lab);
