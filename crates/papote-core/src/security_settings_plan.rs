//! A `papote.set_security_settings` call ([`crate::security_settings_tool`]) checked against
//! the security settings as they stand ([`SecurityNow`]): the [`Plan`] of the change, one
//! [`Step`] per thing that differs, each with the lines that say what it widens and narrows
//! ([`crate::security_settings_effects`]). Pure: the engine reads the settings, shows the card
//! ([`crate::security_settings_card`]) and applies each step in order, over the code Settings
//! uses.
//!
//! Every name is checked here, before any card: an unknown level, row, program, host or
//! secret is refused with the valid ones.

use crate::agent_defaults_plan::{list, named};
use crate::command::grant::CoreGrantChange;
use crate::engine::{MAX_RULES, MAX_SIZE_ROWS};
use crate::permission_items::{ApprovalLevel, Item, LevelOverride, Preset, RiskSizes, SizeRow};
use crate::security_settings::SecurityNow;
use crate::security_settings_effects::{Effect, Line, level_lines, row_text, size_lines};
use crate::security_settings_reach::{permission_step, secret_steps};
use crate::security_settings_tool::{
    Area, LevelEdit, OverrideEdit, SecurityChange, WorkspaceLevelChange,
};

/// What applying a [`Step`] asks of the engine.
#[derive(Debug, Clone, PartialEq)]
pub enum Op {
    /// Save a level, whole, as `settings.saveLevel` does.
    SaveLevel(ApprovalLevel),
    /// Take one of Papote's four levels back to Papote's rows, as `settings.resetLevel` does.
    ResetLevel(String),
    /// Save what the workspace changes in a level, whole, as `settings.saveLevelOverride`
    /// does.
    SaveOverride(LevelOverride),
    /// Drop what the workspace changes in a level, as `settings.revertLevelOverride` does.
    RevertOverride(String),
    /// Save the Risk sizes table, whole, as `settings.saveRiskSizes` does.
    SaveSizes(Vec<SizeRow>),
    /// Papote's table again, as `settings.resetRiskSizes` does.
    ResetSizes,
    /// Change Papote's own permissions in the workspace, as `settings.changeCoreGrant` does.
    CoreGrant(CoreGrantChange),
    /// Remove a secret's value, as `secrets.clear` does.
    RemoveSecret {
        /// The plugin that declares it.
        plugin: String,
        /// Its id.
        id: String,
    },
}

/// One thing a change does, as the card and the result word it, with what applies it.
#[derive(Debug, Clone, PartialEq)]
pub struct Step {
    /// The area the approval level judges it by.
    pub area: Area,
    /// What is changed, and where it counts (a level in every workspace, or in this one).
    pub title: String,
    /// What it widens and narrows; never empty.
    pub lines: Vec<Line>,
    /// What applies it.
    pub op: Op,
}

/// A checked change: every name in it exists, and every step differs from what is saved.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Plan {
    /// The steps: the levels, the workspace's changes of them, the sizes, Papote's own
    /// permissions, then the secrets; none: the call changes nothing.
    pub steps: Vec<Step>,
}

impl Plan {
    /// Whether the settings are already these.
    pub fn unchanged(&self) -> bool {
        self.steps.is_empty()
    }

    /// The areas the change touches, each once, in the plan's order: one act each for the
    /// approval level.
    pub fn areas(&self) -> Vec<Area> {
        let mut areas: Vec<Area> = self.steps.iter().map(|s| s.area).collect();
        areas.dedup();
        areas
    }
}

/// Plans `change` over the settings `now`, with the checks of the Settings pages.
///
/// # Errors
/// The text for the model: an unknown level, row, program, host or secret, each with the
/// valid ones; a locked secret store; a list too long.
pub fn plan(now: &SecurityNow, change: &SecurityChange) -> Result<Plan, String> {
    let mut steps = Vec::new();
    let levels = level_steps(now, change, &mut steps)?;
    // The workspace's changes as the steps before the sizes leave them: a size step is
    // applied after them, so it is judged by the levels as they will answer then.
    let mut overrides = now.overrides.clone();
    for wanted in &change.workspace_levels {
        let Some(step) = override_step(now, &levels, wanted)? else {
            continue;
        };
        match &step.op {
            Op::SaveOverride(own) => {
                overrides.retain(|o| o.level != own.level);
                overrides.push(own.clone());
            }
            Op::RevertOverride(id) => overrides.retain(|o| o.level != *id),
            _ => {}
        }
        steps.push(step);
    }
    steps.extend(size_step(now, change, &judged(&levels, &overrides))?);
    steps.extend(permission_step(now, &change.permissions)?);
    secret_steps(now, &change.remove_secrets, &mut steps)?;
    Ok(Plan { steps })
}

/// The level `id` among `levels`, or the error that lists them.
fn level<'a>(levels: &'a [ApprovalLevel], id: &str) -> Result<&'a ApprovalLevel, String> {
    levels.iter().find(|l| l.id == id).ok_or_else(|| {
        format!(
            "unknown approval level {id:?}; the levels: {}",
            list(levels.iter().map(|l| named(&l.id, &l.name)))
        )
    })
}

fn too_many(what: &str, most: usize) -> String {
    format!("{what} at most {most} rows")
}

/// The steps that change levels for every workspace; answers the levels as they would be
/// after them, which the workspace's changes are then read against.
fn level_steps(
    now: &SecurityNow,
    change: &SecurityChange,
    steps: &mut Vec<Step>,
) -> Result<Vec<ApprovalLevel>, String> {
    let mut levels = now.levels.clone();
    for wanted in &change.levels {
        let before = level(&levels, &wanted.id)?.clone();
        let (after, op) = match &wanted.what {
            LevelEdit::Reset => {
                let preset = Preset::from_id(&wanted.id).ok_or_else(|| {
                    format!(
                        "{:?} is not one of Papote's levels: it has nothing to go back to; \
                         Papote's levels: {}",
                        wanted.id,
                        list(Preset::ALL.iter().map(|p| named(p.id(), p.name())))
                    )
                })?;
                (
                    ApprovalLevel::preset(preset),
                    Op::ResetLevel(wanted.id.clone()),
                )
            }
            LevelEdit::Rules {
                rules,
                everything_else,
            } => {
                let mut after = before.clone();
                if let Some(rules) = rules {
                    if rules.len() > MAX_RULES {
                        return Err(too_many("a level has", MAX_RULES));
                    }
                    after.rules = rules.clone();
                }
                if let Some(state) = everything_else {
                    after.everything_else = *state;
                }
                (after.clone(), Op::SaveLevel(after))
            }
        };
        if after == before {
            continue;
        }
        let mut lines = level_lines(&before, &after, &now.sizes, &now.declared);
        // This workspace's own change of the level is read over the new rows: a state it
        // changes on a row removed, or a row it adds above one changed, answers otherwise here.
        if let Some(own) = now.overrides.iter().find(|o| o.level == wanted.id) {
            let here = level_lines(
                &before.with_overrides(own),
                &after.with_overrides(own),
                &now.sizes,
                &now.declared,
            );
            if here != lines {
                lines.extend(here.into_iter().map(|l| {
                    let text = format!("in this workspace, with its own changes: {}", l.text);
                    Line::new(l.effect, text)
                }));
            }
        }
        steps.push(Step {
            area: Area::ApprovalLevels,
            title: format!(
                "Approval level {} (`{}`), in every workspace",
                before.name, before.id
            ),
            lines,
            op,
        });
        if let Some(at) = levels.iter_mut().find(|l| l.id == wanted.id) {
            *at = after;
        }
    }
    Ok(levels)
}

/// The step that changes what the workspace changes in one level, unless it is that already.
/// A state names a row the level has: one it has not is refused with its rows.
fn override_step(
    now: &SecurityNow,
    levels: &[ApprovalLevel],
    wanted: &WorkspaceLevelChange,
) -> Result<Option<Step>, String> {
    let base = level(levels, &wanted.level)?;
    let none = LevelOverride {
        level: wanted.level.clone(),
        ..Default::default()
    };
    let current = now.overrides.iter().find(|o| o.level == wanted.level);
    let before = current.cloned().unwrap_or_else(|| none.clone());
    let after = match &wanted.what {
        OverrideEdit::Revert => none.clone(),
        OverrideEdit::Change {
            added,
            states,
            everything_else,
        } => {
            let mut after = before.clone();
            if let Some(added) = added {
                after.added = added.clone();
            }
            if let Some(states) = states {
                let has = |item: &Item, size| {
                    base.rules.iter().any(|r| r.item == *item && r.size == size)
                };
                if let Some(missing) = states.iter().find(|s| !has(&s.item, s.size)) {
                    return Err(format!(
                        "the level {:?} has no row {}; its rows: {}",
                        base.id,
                        row_text(&missing.item, missing.size),
                        list(base.rules.iter().map(|r| row_text(&r.item, r.size)))
                    ));
                }
                after.states = states.clone();
            }
            if let Some(state) = everything_else {
                after.everything_else = *state;
            }
            after
        }
    };
    if after.added.len() > MAX_RULES || after.states.len() > MAX_RULES {
        return Err(too_many("a workspace changes", MAX_RULES));
    }
    if after == before {
        return Ok(None);
    }
    let op = if after == none {
        Op::RevertOverride(wanted.level.clone())
    } else {
        Op::SaveOverride(after.clone())
    };
    Ok(Some(Step {
        area: Area::ApprovalLevels,
        title: format!(
            "Approval level {} (`{}`), in this workspace only",
            base.name, base.id
        ),
        lines: level_lines(
            &base.with_overrides(&before),
            &base.with_overrides(&after),
            &now.sizes,
            &now.declared,
        ),
        op,
    }))
}

/// The step that changes the Risk sizes table, unless it is that already, judged by `levels`
/// ([`judged`]). A row to remove that the table lacks is refused with the rows of its kind.
fn size_step(
    now: &SecurityNow,
    change: &SecurityChange,
    levels: &[(String, ApprovalLevel)],
) -> Result<Option<Step>, String> {
    let (after, op, title) = if change.reset_sizes {
        (
            RiskSizes::shipped(),
            Op::ResetSizes,
            "Risk sizes, Papote's table again",
        )
    } else if change.sizes.is_empty() {
        return Ok(None);
    } else {
        let mut after = now.sizes.clone();
        for row in &change.sizes {
            match row.size {
                Some(size) => after.set(row.item.clone(), size),
                None if after.remove(&row.item) => {}
                None => {
                    let kind = row.item.kind();
                    let same = now.sizes.rows().iter().filter(|r| r.item.kind() == kind);
                    return Err(format!(
                        "the Risk sizes table has no row {}; its {kind} rows: {}",
                        row.item,
                        list(same.map(|r| r.item.to_string()))
                    ));
                }
            }
        }
        if after.rows().len() > MAX_SIZE_ROWS {
            return Err(too_many("the Risk sizes table has", MAX_SIZE_ROWS));
        }
        let rows = after.rows().to_vec();
        (after, Op::SaveSizes(rows), "Risk sizes")
    };
    if after == now.sizes {
        return Ok(None);
    }
    let mut items: Vec<Item> = Vec::new();
    for row in now.sizes.rows().iter().chain(after.rows()) {
        if !items.contains(&row.item) {
            items.push(row.item.clone());
        }
    }
    let mut lines = size_lines(&now.sizes, &after, &now.declared, &items, levels);
    if lines.is_empty() {
        // The same rows in another order: saved, and nothing is sized differently.
        lines.push(Line::new(
            Effect::Same,
            "the rows are put in Papote's order",
        ));
    }
    Ok(Some(Step {
        area: Area::RiskSizes,
        title: title.to_owned(),
        lines,
        op,
    }))
}

/// The levels a size change is judged by, named for the card: each of `levels`, and each as
/// this workspace changes it (`overrides`), where it does. Both as the steps before the sizes
/// leave them.
fn judged(levels: &[ApprovalLevel], overrides: &[LevelOverride]) -> Vec<(String, ApprovalLevel)> {
    let mut judged = Vec::new();
    for level in levels {
        judged.push((level.name.clone(), level.clone()));
        if let Some(own) = overrides.iter().find(|o| o.level == level.id) {
            let here = format!("{} in this workspace", level.name);
            judged.push((here, level.with_overrides(own)));
        }
    }
    judged
}

#[cfg(test)]
#[path = "security_settings_plan_tests.rs"]
pub(crate) mod tests;
