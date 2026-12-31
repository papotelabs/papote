//! `papote.get_settings` and `papote.set_settings`: an agent reads and changes the settings of
//! its workspace (Settings › This workspace): the per-turn caps, the Activity log's retention
//! and the plugins' idle stop. The folder and the avatar are not offered: the folder grants
//! reach and is checked by the server, the avatar is the person's.
//!
//! `set_settings` is held on the confirmation gate (a `confirmation` card, `source: "gate"`)
//! where the level asks about `settings.change:<setting>` (Ask every, Ask for shells), and
//! applies at once where it allows it (Only most important, Never ask). The caps of a turn are
//! fixed when it starts, so a new cap applies from the next turn.

use crate::confirm::{ConfirmSource, ConfirmWhy, ConfirmationData};
use crate::conversation::{
    ACTIVITY_KEEP_DAYS_RANGE, ACTIVITY_MAX_ENTRIES_RANGE, COST_CAP_INVALID, COST_CAP_MAX_USD,
    INSTRUCTIONS_MAX_BYTES_RANGE, PLUGIN_IDLE_MINUTES_RANGE, READ_PAGE_MAX_BYTES_RANGE,
    SettingsPatch, WorkspaceSettings, is_valid_cost_cap,
};
use serde::Deserialize;
use serde_json::{Value, json};

/// Dotted name of the read tool.
pub const GET_SETTINGS: &str = "papote.get_settings";
/// Dotted name of the change tool.
pub const SET_SETTINGS: &str = "papote.set_settings";

/// Description of `papote.get_settings`.
pub const GET_SETTINGS_DESCRIPTION: &str = "This workspace's settings: the per-turn caps \
(maxStepsPerTurn; maxCostPerTurn in US dollars on a pay-per-token provider, in percent of the \
plan's 5-hour window on a subscription provider such as Claude Code signed in with a claude.ai \
plan; 0: no cap, the turn never pauses on it), the Activity log's retention (activityKeepDays, \
activityMaxEntries), pluginIdleMinutes (0: never stop), instructionsMaxBytes (the cap on \
.papote/instructions.md and the workspace's agent files that lessons write) and \
readPageMaxBytes (the most bytes one page of papote.read_conversation holds).";

/// Description of `papote.set_settings`.
pub const SET_SETTINGS_DESCRIPTION: &str = "Changes some of this workspace's settings; absent \
fields keep their value. The person confirms the change on a card unless the conversation's \
approval level lets it through; a decline is an error with their reason. The per-turn caps \
apply from the next turn. maxCostPerTurn is in the unit of the conversation's provider: US \
dollars on a pay-per-token provider, percent of the plan's 5-hour window on a subscription \
provider (5 is 5 %). Change a setting only when the person asked for it.";

/// The `inputSchema` of `papote.get_settings`: no parameters.
pub fn get_settings_schema() -> Value {
    json!({ "type": "object", "properties": {}, "additionalProperties": false })
}

/// The `inputSchema` of `papote.set_settings`.
pub fn set_settings_schema() -> Value {
    json!({
        "type": "object",
        "properties": {
            "maxStepsPerTurn": {
                "type": "integer", "minimum": 0,
                "description": "Model calls one turn may make before it pauses. 0: no cap."
            },
            "maxCostPerTurn": {
                "type": "number", "minimum": 0, "maximum": COST_CAP_MAX_USD,
                "description": format!(
                    "What one turn may spend before it pauses: US dollars on a pay-per-token provider, percent of the plan's 5-hour window on a subscription provider (5 is 5 %). At most {COST_CAP_MAX_USD}. 0: no cap."
                )
            },
            "activityKeepDays": {
                "type": "integer",
                "minimum": ACTIVITY_KEEP_DAYS_RANGE.start(),
                "maximum": ACTIVITY_KEEP_DAYS_RANGE.end()
            },
            "activityMaxEntries": {
                "type": "integer",
                "minimum": ACTIVITY_MAX_ENTRIES_RANGE.start(),
                "maximum": ACTIVITY_MAX_ENTRIES_RANGE.end()
            },
            "pluginIdleMinutes": {
                "type": "integer",
                "minimum": PLUGIN_IDLE_MINUTES_RANGE.start(),
                "maximum": PLUGIN_IDLE_MINUTES_RANGE.end(),
                "description": "0: never stop an idle plugin."
            },
            "instructionsMaxBytes": {
                "type": "integer",
                "minimum": INSTRUCTIONS_MAX_BYTES_RANGE.start(),
                "maximum": INSTRUCTIONS_MAX_BYTES_RANGE.end(),
                "description": "The most bytes a lesson may grow .papote/instructions.md or a workspace agent file to."
            },
            "readPageMaxBytes": {
                "type": "integer",
                "minimum": READ_PAGE_MAX_BYTES_RANGE.start(),
                "maximum": READ_PAGE_MAX_BYTES_RANGE.end(),
                "description": "The most bytes one page of papote.read_conversation holds."
            }
        },
        "additionalProperties": false
    })
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct SetInput {
    max_steps_per_turn: Option<u32>,
    max_cost_per_turn: Option<f64>,
    activity_keep_days: Option<u32>,
    activity_max_entries: Option<u32>,
    plugin_idle_minutes: Option<u32>,
    instructions_max_bytes: Option<u32>,
    read_page_max_bytes: Option<u32>,
}

/// Checks a `papote.get_settings` call: it takes no parameters.
pub fn parse_get(input: &Value) -> Result<(), String> {
    match input {
        Value::Null => Ok(()),
        Value::Object(o) if o.is_empty() => Ok(()),
        _ => Err("invalid params: papote.get_settings takes no parameters".into()),
    }
}

/// Checks a `papote.set_settings` call, with the same bounds as Settings › This workspace, so
/// the person is never asked to confirm a change that would be refused.
pub fn parse_set(input: &Value) -> Result<SettingsPatch, String> {
    let i: SetInput =
        serde_json::from_value(input.clone()).map_err(|e| format!("invalid params: {e}"))?;
    let range = |name: &str, v: Option<u32>, r: std::ops::RangeInclusive<u32>| match v {
        Some(v) if !r.contains(&v) => Err(format!(
            "invalid params: {name} must be from {} to {}",
            r.start(),
            r.end()
        )),
        _ => Ok(()),
    };
    // maxStepsPerTurn: any u32, 0 being no cap.
    if let Some(c) = i.max_cost_per_turn
        && !is_valid_cost_cap(c)
    {
        return Err(format!("invalid params: {COST_CAP_INVALID}"));
    }
    range(
        "activityKeepDays",
        i.activity_keep_days,
        ACTIVITY_KEEP_DAYS_RANGE,
    )?;
    range(
        "activityMaxEntries",
        i.activity_max_entries,
        ACTIVITY_MAX_ENTRIES_RANGE,
    )?;
    range(
        "pluginIdleMinutes",
        i.plugin_idle_minutes,
        PLUGIN_IDLE_MINUTES_RANGE,
    )?;
    range(
        "instructionsMaxBytes",
        i.instructions_max_bytes,
        INSTRUCTIONS_MAX_BYTES_RANGE,
    )?;
    range(
        "readPageMaxBytes",
        i.read_page_max_bytes,
        READ_PAGE_MAX_BYTES_RANGE,
    )?;
    let patch = SettingsPatch {
        max_steps_per_turn: i.max_steps_per_turn,
        max_cost_per_turn: i.max_cost_per_turn,
        activity_keep_days: i.activity_keep_days,
        activity_max_entries: i.activity_max_entries,
        plugin_idle_minutes: i.plugin_idle_minutes,
        instructions_max_bytes: i.instructions_max_bytes,
        read_page_max_bytes: i.read_page_max_bytes,
        ..Default::default()
    };
    if patch == SettingsPatch::default() {
        return Err("invalid params: name at least one setting to change".into());
    }
    Ok(patch)
}

/// The answer of `papote.get_settings`: the settings as JSON, then a line naming the per-turn
/// caps that are 0, so an agent never reads 0 as "no step allowed".
pub fn get_text(settings: &WorkspaceSettings) -> String {
    let mut text = serde_json::to_string_pretty(settings).unwrap_or_default();
    let mut uncapped = Vec::new();
    if settings.max_steps_per_turn == 0 {
        uncapped.push("maxStepsPerTurn");
    }
    if settings.max_cost_per_turn == 0.0 {
        uncapped.push("maxCostPerTurn");
    }
    if !uncapped.is_empty() {
        text.push_str(&format!("\n\n{} 0: no cap.", uncapped.join(" and ")));
    }
    text
}

/// How a per-turn cap of 0 reads in a card or a result.
const NO_CAP: &str = "0 (no cap)";

/// Each changed setting as `(name, now, after)`, in the schema's order.
pub fn changes(
    now: &WorkspaceSettings,
    patch: &SettingsPatch,
) -> Vec<(&'static str, String, String)> {
    // The cap's unit follows the conversation's provider: dollars, or percent of the plan.
    let cost = |v: f64| {
        if v == 0.0 {
            NO_CAP.to_owned()
        } else {
            format!("${v} or {v} % of the plan")
        }
    };
    let steps = |v: u32| {
        if v == 0 {
            NO_CAP.to_owned()
        } else {
            v.to_string()
        }
    };
    let mut out = Vec::new();
    if let Some(v) = patch.max_steps_per_turn {
        out.push(("maxStepsPerTurn", steps(now.max_steps_per_turn), steps(v)));
    }
    if let Some(v) = patch.max_cost_per_turn {
        out.push(("maxCostPerTurn", cost(now.max_cost_per_turn), cost(v)));
    }
    if let Some(v) = patch.activity_keep_days {
        out.push((
            "activityKeepDays",
            now.activity_keep_days.to_string(),
            v.to_string(),
        ));
    }
    if let Some(v) = patch.activity_max_entries {
        out.push((
            "activityMaxEntries",
            now.activity_max_entries.to_string(),
            v.to_string(),
        ));
    }
    if let Some(v) = patch.plugin_idle_minutes {
        out.push((
            "pluginIdleMinutes",
            now.plugin_idle_minutes.to_string(),
            v.to_string(),
        ));
    }
    if let Some(v) = patch.instructions_max_bytes {
        out.push((
            "instructionsMaxBytes",
            now.instructions_max_bytes.to_string(),
            v.to_string(),
        ));
    }
    if let Some(v) = patch.read_page_max_bytes {
        out.push((
            "readPageMaxBytes",
            now.read_page_max_bytes.to_string(),
            v.to_string(),
        ));
    }
    out
}

/// The gate card's data for a change: the settings, now and after, in a table.
pub fn confirmation(now: &WorkspaceSettings, patch: &SettingsPatch) -> ConfirmationData {
    let mut details = String::from("| Setting | Now | After |\n|---|---|---|\n");
    for (name, before, after) in changes(now, patch) {
        details.push_str(&format!("| {name} | {before} | {after} |\n"));
    }
    if patch.max_steps_per_turn.is_some() || patch.max_cost_per_turn.is_some() {
        details.push_str("\nThe per-turn caps apply from the next turn.");
    }
    ConfirmationData {
        tool: Some(SET_SETTINGS.into()),
        ..ConfirmationData::of(
            ConfirmSource::Gate,
            "Change this workspace's settings".into(),
            details,
            ConfirmWhy::ChangesWorkspace,
        )
    }
}

/// The result of an applied change.
pub fn changed_text(before: &WorkspaceSettings, patch: &SettingsPatch, asked: bool) -> String {
    let list: Vec<String> = changes(before, patch)
        .into_iter()
        .map(|(n, b, a)| format!("{n} {b} → {a}"))
        .collect();
    let mut text = format!("Settings changed: {}.", list.join(", "));
    if patch.max_steps_per_turn.is_some() || patch.max_cost_per_turn.is_some() {
        text.push_str(" The per-turn caps apply from the next turn.");
    }
    if !asked {
        text.push_str(" (Not asked: your approval level lets this through.)");
    }
    text
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_set_checks_bounds_and_needs_a_field() {
        let p = parse_set(&json!({ "maxCostPerTurn": 20.0 })).unwrap();
        assert_eq!(p.max_cost_per_turn, Some(20.0));
        assert!(parse_set(&json!({})).is_err());
        // 0: no cap.
        let p = parse_set(&json!({ "maxStepsPerTurn": 0, "maxCostPerTurn": 0 })).unwrap();
        assert_eq!(
            (p.max_steps_per_turn, p.max_cost_per_turn),
            (Some(0), Some(0.0))
        );
        assert!(parse_set(&json!({ "maxStepsPerTurn": -1 })).is_err());
        assert!(parse_set(&json!({ "maxCostPerTurn": -1 })).is_err());
        assert!(parse_set(&json!({ "maxCostPerTurn": 0.0000001 })).is_err());
        assert!(parse_set(&json!({ "maxCostPerTurn": 1e20 })).is_err());
        assert!(parse_set(&json!({ "maxCostPerTurn": 10000.0 })).is_ok());
        assert!(parse_set(&json!({ "maxCostPerTurn": 10000.01 })).is_err());
        assert!(parse_set(&json!({ "activityKeepDays": 0 })).is_err());
        assert!(parse_set(&json!({ "pluginIdleMinutes": 0 })).is_ok());
        assert!(
            parse_set(&json!({ "folder": "C:/x" })).is_err(),
            "folder is not offered"
        );
        assert!(
            parse_set(&json!({ "avatar": null })).is_err(),
            "avatar is not offered"
        );
    }

    #[test]
    fn cost_cap_validity_at_its_edges() {
        for ok in [0.0, 0.000001, 1.0, 10000.0, COST_CAP_MAX_USD] {
            assert!(is_valid_cost_cap(ok), "{ok}");
        }
        for bad in [
            10000.0000001,
            10000.01,
            1e20,
            -1.0,
            0.0000001,
            f64::NAN,
            f64::INFINITY,
            f64::NEG_INFINITY,
        ] {
            assert!(!is_valid_cost_cap(bad), "{bad}");
        }
    }

    #[test]
    fn the_schema_maximum_is_the_cost_cap_maximum() {
        let schema = set_settings_schema();
        let max = &schema["properties"]["maxCostPerTurn"]["maximum"];
        assert_eq!(max.as_f64(), Some(COST_CAP_MAX_USD));
    }

    #[test]
    fn confirmation_shows_now_and_after() {
        let now = WorkspaceSettings {
            max_steps_per_turn: 100,
            max_cost_per_turn: 5.0,
            ..Default::default()
        };
        let patch = parse_set(&json!({ "maxCostPerTurn": 20, "maxStepsPerTurn": 300 })).unwrap();
        let data = confirmation(&now, &patch);
        assert_eq!(data.source, ConfirmSource::Gate);
        assert!(
            data.details.contains("| maxStepsPerTurn | 100 | 300 |"),
            "{}",
            data.details
        );
        assert!(
            data.details
                .contains("| maxCostPerTurn | $5 or 5 % of the plan | $20 or 20 % of the plan |"),
            "{}",
            data.details
        );
        assert_eq!(
            changed_text(&now, &patch, true),
            "Settings changed: maxStepsPerTurn 100 → 300, maxCostPerTurn $5 or 5 % of the plan → $20 or 20 % of the plan. \
             The per-turn caps apply from the next turn."
        );
    }

    #[test]
    fn a_cap_of_zero_reads_as_no_cap() {
        let now = WorkspaceSettings::default();
        assert_eq!((now.max_steps_per_turn, now.max_cost_per_turn), (0, 0.0));
        let patch = parse_set(&json!({ "maxStepsPerTurn": 50 })).unwrap();
        assert!(
            confirmation(&now, &patch)
                .details
                .contains("| maxStepsPerTurn | 0 (no cap) | 50 |")
        );
        assert!(get_text(&now).ends_with("\n\nmaxStepsPerTurn and maxCostPerTurn 0: no cap."));
        let capped = WorkspaceSettings {
            max_steps_per_turn: 100,
            max_cost_per_turn: 5.0,
            ..Default::default()
        };
        assert!(!get_text(&capped).contains("no cap"));
    }

    #[test]
    fn get_takes_no_parameters() {
        assert!(parse_get(&json!({})).is_ok());
        assert!(parse_get(&json!({ "x": 1 })).is_err());
    }
}
