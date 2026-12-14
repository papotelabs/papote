//! The shape of a `papote.get_security_settings` and of a `papote.set_security_settings` call
//! ([`crate::security_settings_tool`]): unknown fields refused, and the names that never
//! change (the sections, the states, the sizes, the kinds of an item) checked here, each
//! refusal listing the valid ones. Whether a level, a row, a program or a secret exists
//! depends on the settings as they stand: that is [`crate::security_settings_plan::plan`]'s.

use crate::command::grant::CoreGrantChange;
use crate::permission_items::{Item, Kind, Rule, SizeCondition, State, StateOverride};
use crate::security_settings_tool::{
    Area, CONDITIONS, LevelChange, LevelEdit, OverrideEdit, SIZES, STATES, SecretRef,
    SecurityChange, SizeChange, WorkspaceLevelChange, condition_word, names, size_word, state_word,
};
use serde::Deserialize;
use serde_json::{Value, json};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct GetInput {
    #[serde(default)]
    sections: Option<Vec<String>>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct SetInput {
    approval_levels: Option<LevelsInput>,
    risk_sizes: Option<SizesInput>,
    papote_permissions: Option<PermissionsInput>,
    secrets: Option<SecretsInput>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct LevelsInput {
    #[serde(default)]
    levels: Vec<LevelInput>,
    #[serde(default)]
    workspace_changes: Vec<WorkspaceInput>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct LevelInput {
    id: String,
    rules: Option<Vec<RuleInput>>,
    everything_else: Option<String>,
    #[serde(default)]
    reset: bool,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct WorkspaceInput {
    level: String,
    added: Option<Vec<RuleInput>>,
    states: Option<Vec<StateInput>>,
    #[serde(default, deserialize_with = "crate::present::deserialize")]
    everything_else: Option<Option<String>>,
    #[serde(default)]
    revert: bool,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct RuleInput {
    item: String,
    size: Option<String>,
    state: String,
    #[serde(default)]
    once_a_turn: bool,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct StateInput {
    item: String,
    size: Option<String>,
    state: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct SizesInput {
    #[serde(default)]
    rows: Vec<SizeInput>,
    #[serde(default)]
    reset: bool,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct SizeInput {
    item: String,
    // Required: a row named without a size says nothing.
    #[serde(deserialize_with = "crate::present::deserialize")]
    size: Option<Option<String>>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct PermissionsInput {
    #[serde(default)]
    add_programs: Vec<String>,
    #[serde(default)]
    remove_programs: Vec<String>,
    #[serde(default)]
    add_hosts: Vec<String>,
    #[serde(default)]
    remove_hosts: Vec<String>,
    #[serde(default)]
    block: Vec<String>,
    #[serde(default)]
    unblock: Vec<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct SecretsInput {
    #[serde(default)]
    remove: Vec<SecretInput>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct SecretInput {
    plugin: String,
    id: String,
}

/// Checks a `papote.get_security_settings` call: the sections to read, in the tools' order
/// (all when none is named). An unknown one is refused with the valid ones.
pub fn parse_get(input: &Value) -> Result<Vec<Area>, String> {
    let empty = json!({});
    let input = if input.is_null() { &empty } else { input };
    let input: GetInput =
        serde_json::from_value(input.clone()).map_err(|e| format!("invalid params: {e}"))?;
    let mut sections = Vec::new();
    for name in input.sections.unwrap_or_default() {
        let area = Area::parse(name.trim()).ok_or_else(|| {
            format!(
                "unknown section {name:?}; the sections: {}",
                names(&Area::ALL, Area::as_str).join(", ")
            )
        })?;
        sections.push(area);
    }
    if sections.is_empty() {
        return Ok(Area::ALL.to_vec());
    }
    sections.sort_unstable();
    sections.dedup();
    Ok(sections)
}

/// The value of `all` written `text`, or the refusal that lists them.
fn known<T: Copy>(
    text: &str,
    what: &str,
    all: &[T],
    word: impl Fn(T) -> &'static str,
) -> Result<T, String> {
    let found = all.iter().copied().find(|v| word(*v) == text.trim());
    found.ok_or_else(|| {
        format!(
            "unknown {what} {text:?}; the {what}s: {}",
            names(all, &word).join(", ")
        )
    })
}

fn state(text: &str) -> Result<State, String> {
    known(text, "state", &STATES, state_word)
}

fn condition(text: Option<&str>) -> Result<SizeCondition, String> {
    match text {
        Some(text) => known(text, "size condition", &CONDITIONS, condition_word),
        None => Ok(SizeCondition::Any),
    }
}

/// The item `text` names; the error names the kinds when its kind is unknown.
fn item(text: &str) -> Result<Item, String> {
    Item::parse(text.trim()).map_err(|e| e.to_string())
}

/// A rule as given. "Once a turn" is kept only on an Ask rule, as Settings saves it.
fn rule(input: RuleInput) -> Result<Rule, String> {
    let state = state(&input.state)?;
    Ok(Rule {
        item: item(&input.item)?,
        size: condition(input.size.as_deref())?,
        state,
        once_a_turn: input.once_a_turn && state == State::Ask,
    })
}

fn rules(input: Vec<RuleInput>) -> Result<Vec<Rule>, String> {
    input.into_iter().map(rule).collect()
}

fn state_override(input: StateInput) -> Result<StateOverride, String> {
    Ok(StateOverride {
        item: item(&input.item)?,
        size: condition(input.size.as_deref())?,
        state: state(&input.state)?,
    })
}

/// A level id as given, trimmed; refused when empty or named twice in `list`.
fn level_id(text: &str, seen: &mut Vec<String>, list: &str) -> Result<String, String> {
    let id = text.trim().to_owned();
    if id.is_empty() {
        return Err(format!("invalid params: {list} names a level by its id"));
    }
    if seen.contains(&id) {
        return Err(format!(
            "invalid params: {list} names the level {id:?} twice"
        ));
    }
    seen.push(id.clone());
    Ok(id)
}

fn level_change(input: LevelInput, seen: &mut Vec<String>) -> Result<LevelChange, String> {
    let id = level_id(&input.id, seen, "approvalLevels.levels")?;
    let edits = input.rules.is_some() || input.everything_else.is_some();
    let what = match (input.reset, edits) {
        (true, true) => {
            return Err(format!(
                "invalid params: the level {id:?} is reset or given rules, not both"
            ));
        }
        (false, false) => {
            return Err(format!(
                "invalid params: say what changes in the level {id:?}: rules, everythingElse or \
                 reset"
            ));
        }
        (true, false) => LevelEdit::Reset,
        (false, true) => LevelEdit::Rules {
            rules: input.rules.map(rules).transpose()?,
            everything_else: input.everything_else.as_deref().map(state).transpose()?,
        },
    };
    Ok(LevelChange { id, what })
}

fn workspace_change(
    input: WorkspaceInput,
    seen: &mut Vec<String>,
) -> Result<WorkspaceLevelChange, String> {
    let level = level_id(&input.level, seen, "approvalLevels.workspaceChanges")?;
    let edits = input.added.is_some() || input.states.is_some() || input.everything_else.is_some();
    let what = match (input.revert, edits) {
        (true, true) => {
            return Err(format!(
                "invalid params: this workspace's changes of the level {level:?} are reverted \
                 or given, not both"
            ));
        }
        (false, false) => {
            return Err(format!(
                "invalid params: say what this workspace changes in the level {level:?}: added, \
                 states, everythingElse or revert"
            ));
        }
        (true, false) => OverrideEdit::Revert,
        (false, true) => {
            let states = match input.states {
                Some(rows) => Some(
                    rows.into_iter()
                        .map(state_override)
                        .collect::<Result<Vec<_>, _>>()?,
                ),
                None => None,
            };
            let everything_else = match input.everything_else {
                Some(Some(text)) => Some(Some(state(&text)?)),
                Some(None) => Some(None),
                None => None,
            };
            OverrideEdit::Change {
                added: input.added.map(rules).transpose()?,
                states,
                everything_else,
            }
        }
    };
    Ok(WorkspaceLevelChange { level, what })
}

fn size_changes(input: SizesInput, change: &mut SecurityChange) -> Result<(), String> {
    if input.reset && !input.rows.is_empty() {
        return Err("invalid params: riskSizes is reset or given rows, not both".into());
    }
    change.reset_sizes = input.reset;
    for row in input.rows {
        let item = item(&row.item)?;
        if item.kind() == Kind::PluginGrant {
            return Err(format!(
                "{item} has no row of its own: a grant takes the size of what it wraps"
            ));
        }
        if change.sizes.iter().any(|s| s.item == item) {
            return Err(format!("invalid params: riskSizes.rows names {item} twice"));
        }
        let size = match row.size.flatten() {
            Some(text) => Some(known(&text, "size", &SIZES, size_word)?),
            None => None,
        };
        change.sizes.push(SizeChange { item, size });
    }
    Ok(())
}

/// The entries of one list of `papotePermissions`, trimmed, each once.
fn entries(input: Vec<String>, list: &str) -> Result<Vec<String>, String> {
    let mut out: Vec<String> = Vec::new();
    for text in input {
        let text = text.trim().to_owned();
        if text.is_empty() {
            return Err(format!(
                "invalid params: papotePermissions.{list} has an empty entry"
            ));
        }
        if !out.contains(&text) {
            out.push(text);
        }
    }
    Ok(out)
}

/// Checks the shape of a `papote.set_security_settings` call: at least one setting, states,
/// sizes and item kinds that exist (an unknown one is refused with the valid ones).
pub fn parse_set(input: &Value) -> Result<SecurityChange, String> {
    let input: SetInput =
        serde_json::from_value(input.clone()).map_err(|e| format!("invalid params: {e}"))?;
    let mut change = SecurityChange::default();
    if let Some(levels) = input.approval_levels {
        let mut seen = Vec::new();
        for level in levels.levels {
            change.levels.push(level_change(level, &mut seen)?);
        }
        let mut seen = Vec::new();
        for workspace in levels.workspace_changes {
            let planned = workspace_change(workspace, &mut seen)?;
            change.workspace_levels.push(planned);
        }
    }
    if let Some(sizes) = input.risk_sizes {
        size_changes(sizes, &mut change)?;
    }
    if let Some(p) = input.papote_permissions {
        change.permissions = CoreGrantChange {
            add_programs: entries(p.add_programs, "addPrograms")?,
            remove_programs: entries(p.remove_programs, "removePrograms")?,
            add_network: entries(p.add_hosts, "addHosts")?,
            remove_network: entries(p.remove_hosts, "removeHosts")?,
            unblock: entries(p.unblock, "unblock")?,
            block: entries(p.block, "block")?,
        };
    }
    for secret in input.secrets.map(|s| s.remove).unwrap_or_default() {
        let wanted = SecretRef {
            plugin: secret.plugin.trim().to_owned(),
            id: secret.id.trim().to_owned(),
        };
        if wanted.plugin.is_empty() || wanted.id.is_empty() {
            return Err(
                "invalid params: secrets.remove names a secret by its plugin and id".into(),
            );
        }
        if !change.remove_secrets.contains(&wanted) {
            change.remove_secrets.push(wanted);
        }
    }
    if change == SecurityChange::default() {
        return Err("invalid params: name at least one setting to change".into());
    }
    Ok(change)
}
