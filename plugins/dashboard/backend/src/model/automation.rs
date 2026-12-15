//! A Note's `config.automation` (wiki: Automated notes › Settings of an automated note): the
//! prompt each run sends, the agent chip's choice and the trigger. It comes with the file, so it
//! is read as untrusted like the rest: an unknown key, a wrong type or a range not held makes the
//! whole file unreadable ([`check`], called by the panel's reader). The core checks the agent, the
//! provider, the model and the effort against what this computer has; here they are only names.

use super::{Book, Panel, only};
use serde_json::{Map, Value, json};

/// The key of a Note's config that makes it automated.
pub const KEY: &str = "automation";
/// The longest prompt, in characters.
pub const MAX_PROMPT: usize = 4000;
/// The longest period of "every N hours" (a week).
pub const MAX_HOURS: u64 = 168;
/// The longest agent, provider, model or effort name, in characters: what the agent chip keeps
/// (`AGENT_CHIP_TEXT_MAX` of `@papote/plugin`, a JavaScript string's length, never fewer
/// characters than that), so whatever the person picks in the chip is saved.
const MAX_NAME: usize = 200;

/// A name the chip saved: text of 1 to [`MAX_NAME`] characters, no control character.
fn name(what: &str, o: &Map<String, Value>, key: &str, required: bool) -> Result<(), String> {
    match o.get(key) {
        None if !required => Ok(()),
        Some(Value::String(s)) if !s.trim().is_empty() && s.chars().count() <= MAX_NAME && !s.chars().any(char::is_control) => Ok(()),
        _ => Err(format!("{what}: {key} is not a name of 1 to {MAX_NAME} characters")),
    }
}

/// `HH:MM`, 24-hour, both parts two digits: one time has one spelling, as the core reads it.
pub fn is_time(at: &str) -> bool {
    let b = at.as_bytes();
    let two = |i: usize| b[i].is_ascii_digit() && b[i + 1].is_ascii_digit();
    b.len() == 5 && b[2] == b':' && two(0) && two(3) && &at[..2] < "24" && &at[3..] < "60"
}

fn check_trigger(what: &str, v: Option<&Value>) -> Result<(), String> {
    let t = v.and_then(Value::as_object).ok_or_else(|| format!("{what} has no object \"trigger\""))?;
    let what = format!("{what}: its trigger");
    match t.get("kind").and_then(Value::as_str) {
        Some("manual" | "start") => only(&what, t, &["kind"]),
        Some("every") => {
            only(&what, t, &["kind", "hours"])?;
            match t.get("hours").and_then(Value::as_u64) {
                Some(1..=MAX_HOURS) => Ok(()),
                _ => Err(format!("{what}: hours is not a whole number, 1 to {MAX_HOURS}")),
            }
        }
        Some("daily") => {
            only(&what, t, &["kind", "at"])?;
            match t.get("at").and_then(Value::as_str) {
                Some(at) if is_time(at) => Ok(()),
                _ => Err(format!("{what}: at is not a time written HH:MM, 00:00 to 23:59")),
            }
        }
        _ => Err(format!("{what}: its kind is none of manual, every, start and daily")),
    }
}

/// Checks the `automation` of the Note `what` names ("panel p_…").
pub fn check(what: &str, v: &Value) -> Result<(), String> {
    let o = v.as_object().ok_or_else(|| format!("{what}: automation is not an object"))?;
    let what = format!("{what}: its automation");
    only(&what, o, &["prompt", "agent", "provider", "model", "effort", "trigger"])?;
    let prompt = o
        .get("prompt")
        .and_then(Value::as_str)
        .ok_or_else(|| format!("{what} has no string \"prompt\""))?;
    let chars = prompt.chars().count();
    if prompt.trim().is_empty() || chars > MAX_PROMPT {
        return Err(format!("{what}: the prompt has {chars} characters, and 1 to 4,000 are allowed"));
    }
    name(&what, o, "agent", true)?;
    for key in ["provider", "model", "effort"] {
        name(&what, o, key, false)?;
    }
    check_trigger(&what, o.get("trigger"))
}

/// The entry `automation.sync` takes for an automated note: its automation, its id as the key,
/// its title, and the most a run's output may be (the agent is told it).
pub fn entry(p: &Panel, max_output_kb: usize) -> Option<Value> {
    let mut e = p.automation()?.clone();
    e.insert("key".into(), json!(p.id));
    e.insert("title".into(), json!(p.title));
    e.insert("maxOutputKB".into(), json!(max_output_kb));
    Some(Value::Object(e))
}

/// Every automated note of the file, in the file's order: the plugin's whole list.
pub fn entries(book: &Book, max_output_kb: usize) -> Vec<Value> {
    book.dashboards.iter().flat_map(|d| &d.panels).filter_map(|p| entry(p, max_output_kb)).collect()
}

/// `value` with every object's keys sorted, as the core writes it before hashing.
fn canonical(value: &Value) -> Value {
    match value {
        Value::Object(map) => {
            let mut keys: Vec<&String> = map.keys().collect();
            keys.sort_unstable();
            Value::Object(keys.into_iter().map(|k| (k.clone(), canonical(&map[k]))).collect())
        }
        Value::Array(items) => Value::Array(items.iter().map(canonical).collect()),
        other => other.clone(),
    }
}

/// The approval hash of an automation, as the core computes it (`Automation::hash` in
/// `crates/papote-core/src/automation/mod.rs`): the SHA-256, lowercase hex, of the canonical JSON
/// of prompt, agent, provider, model, effort and trigger, an absent option written `null`. The view
/// approves this hash for the automation it shows: the core refuses it once it holds another.
pub fn hash(a: &Map<String, Value>) -> String {
    use sha2::{Digest, Sha256};
    let field = |k: &str| a.get(k).cloned().unwrap_or(Value::Null);
    let v = json!({
        "prompt": field("prompt"),
        "agent": field("agent"),
        "provider": field("provider"),
        "model": field("model"),
        "effort": field("effort"),
        "trigger": field("trigger"),
    });
    let text = canonical(&v).to_string();
    Sha256::digest(text.as_bytes()).iter().map(|b| format!("{b:02x}")).collect()
}

/// `{ <panel id>: <hash> }` of the automated notes of `panels`, for the view to approve what it shows.
pub fn hashes<'a>(panels: impl IntoIterator<Item = &'a Panel>) -> Value {
    let map: Map<String, Value> = panels
        .into_iter()
        .filter_map(|p| p.automation().map(|a| (p.id.clone(), json!(hash(a)))))
        .collect();
    Value::Object(map)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Unreadable, parse};

    fn file(config: Value) -> String {
        json!({ "version": 1, "dashboards": [{ "id": "d_a", "name": "A", "icon": "house", "panels": [
            { "id": "p_n", "plugin": "dashboard", "panel": "note", "title": "Markets", "width": 2, "height": "fit", "column": 1, "row": 1, "config": config },
        ] }] })
        .to_string()
    }

    fn automation(change: impl FnOnce(&mut Value)) -> Value {
        let mut a = json!({ "prompt": "Recap the news.", "agent": "assistant", "trigger": { "kind": "daily", "at": "07:30" } });
        change(&mut a);
        a
    }

    fn refused(a: Value) -> String {
        match parse(&file(json!({ "automation": a }))) {
            Err(Unreadable::Invalid(why)) => why,
            other => panic!("read: {other:?}"),
        }
    }

    #[test]
    fn an_automated_note_is_read_with_each_trigger_and_listed_for_the_core() {
        for trigger in [
            json!({ "kind": "manual" }),
            json!({ "kind": "start" }),
            json!({ "kind": "every", "hours": 1 }),
            json!({ "kind": "every", "hours": 168 }),
            json!({ "kind": "daily", "at": "00:00" }),
            json!({ "kind": "daily", "at": "23:59" }),
        ] {
            let a = automation(|a| a["trigger"] = trigger.clone());
            assert!(parse(&file(json!({ "automation": a }))).is_ok(), "{trigger}");
        }
        let a = automation(|a| {
            a["provider"] = json!("anthropic");
            a["model"] = json!("balanced");
            a["effort"] = json!("low");
        });
        // A text beside the automation is kept, and is no part of what the core is sent.
        let book = parse(&file(json!({ "automation": a, "text": "old" }))).unwrap();
        let p = &book.dashboards[0].panels[0];
        assert_eq!(p.config["text"], "old");
        assert_eq!(
            entries(&book, 32),
            [
                json!({ "key": "p_n", "title": "Markets", "maxOutputKB": 32, "prompt": "Recap the news.", "agent": "assistant",
                "provider": "anthropic", "model": "balanced", "effort": "low", "trigger": { "kind": "daily", "at": "07:30" } })
            ]
        );
        // A plain note lists nothing.
        assert!(entries(&parse(&file(json!({ "text": "hi" }))).unwrap(), 32).is_empty());
    }

    #[test]
    fn a_wrong_type_or_range_makes_the_file_unreadable() {
        assert!(refused(json!("daily")).contains("automation is not an object"));
        assert!(refused(automation(|a| a["approval"] = json!("never-ask"))).contains("a key \"approval\""));
        assert!(refused(automation(|a| a["prompt"] = json!(3))).contains("no string \"prompt\""));
        assert!(refused(automation(|a| a["prompt"] = json!("  "))).contains("the prompt has 2 characters"));
        assert!(refused(automation(|a| a["prompt"] = json!("é".repeat(4001)))).contains("4001 characters"));
        assert!(parse(&file(json!({ "automation": automation(|a| a["prompt"] = json!("é".repeat(4000))) }))).is_ok());
        assert!(refused(automation(|a| a["agent"] = json!(""))).contains("agent is not a name"));
        let no_agent = automation(|a| {
            a.as_object_mut().unwrap().remove("agent");
        });
        assert!(refused(no_agent).contains("agent is not a name"));
        assert!(refused(automation(|a| a["model"] = json!(["opus"]))).contains("model is not a name"));
        assert!(refused(automation(|a| a["effort"] = json!("x".repeat(201)))).contains("effort is not a name"));
        // As long as the chip keeps: a model of 200 characters is saved.
        let long = automation(|a| a["model"] = json!("m".repeat(200)));
        assert!(parse(&file(json!({ "automation": long }))).is_ok());
        assert!(refused(automation(|a| a["provider"] = json!("a\nb"))).contains("provider is not a name"));
        assert!(refused(automation(|a| a["trigger"] = json!("daily"))).contains("no object \"trigger\""));
        for (trigger, why) in [
            (json!({}), "its kind is none of"),
            (json!({ "kind": "hourly" }), "its kind is none of"),
            (json!({ "kind": "manual", "at": "07:30" }), "a key \"at\""),
            (json!({ "kind": "every" }), "hours is not a whole number"),
            (json!({ "kind": "every", "hours": 0 }), "hours is not a whole number"),
            (json!({ "kind": "every", "hours": 169 }), "hours is not a whole number"),
            (json!({ "kind": "every", "hours": 2.5 }), "hours is not a whole number"),
            (json!({ "kind": "every", "hours": "2" }), "hours is not a whole number"),
            (json!({ "kind": "daily" }), "at is not a time"),
            (json!({ "kind": "daily", "at": "7:30" }), "at is not a time"),
            (json!({ "kind": "daily", "at": "24:00" }), "at is not a time"),
            (json!({ "kind": "daily", "at": "07:60" }), "at is not a time"),
            (json!({ "kind": "daily", "at": "07h30" }), "at is not a time"),
            (json!({ "kind": "daily", "at": "07:30", "hours": 2 }), "a key \"hours\""),
        ] {
            let got = refused(automation(|a| a["trigger"] = trigger.clone()));
            assert!(got.contains(why), "{trigger}: {got}");
        }
    }

    #[test]
    fn the_hash_is_the_cores_whatever_the_files_key_order() {
        // The SHA-256 of the canonical JSON the core hashes (`Automation::hash`), worked out apart.
        let a = automation(|_| {});
        assert_eq!(hash(a.as_object().unwrap()), "07a1ca4dd88cf97043c02954f7d1b5922f54cafd73d6aeacfbf270d9809631a7");
        let text = r#"{ "trigger": { "kind": "every", "hours": 2 }, "provider": "anthropic", "model": "balanced",
            "effort": "low", "agent": "wiki.writer", "prompt": "Récap \"x\"\n" }"#;
        let b: Value = serde_json::from_str(text).unwrap();
        assert_eq!(hash(b.as_object().unwrap()), "68acd8bd2b6c29b6043da6a255aee978a972fd0fff6021545195e0409881333f");
        // Only what decides a run counts: the title and the key do not; the trigger does.
        let book = parse(&file(json!({ "automation": a, "text": "old" }))).unwrap();
        assert_eq!(
            hashes(&book.dashboards[0].panels),
            json!({ "p_n": "07a1ca4dd88cf97043c02954f7d1b5922f54cafd73d6aeacfbf270d9809631a7" })
        );
        let other = automation(|a| a["trigger"] = json!({ "kind": "manual" }));
        assert_ne!(hash(other.as_object().unwrap()), hash(a.as_object().unwrap()));
        assert_eq!(hashes(&parse(&file(json!({ "text": "hi" }))).unwrap().dashboards[0].panels), json!({}));
    }

    #[test]
    fn only_a_note_is_automated() {
        // Another panel's config is its own: an `automation` there is neither checked nor listed.
        let text = file(json!({ "automation": "mine" })).replace("\"note\"", "\"todos\"");
        let book = parse(&text).unwrap();
        assert!(book.dashboards[0].panels[0].automation().is_none());
        assert!(entries(&book, 32).is_empty());
    }
}
