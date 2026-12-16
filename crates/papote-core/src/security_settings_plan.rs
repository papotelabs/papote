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
use crate::permission_items::{ApprovalLevel, Item, Preset, RiskSizes, SizeRow};
use crate::security_settings::SecurityNow;
use crate::security_settings_effects::{Effect, Line, level_lines, size_lines};
use crate::security_settings_reach::{permission_step, secret_steps};
use crate::security_settings_tool::{Area, LevelEdit, SecurityChange};

/// What applying a [`Step`] asks of the engine.
#[derive(Debug, Clone, PartialEq)]
pub enum Op {
    /// Save a level of the target, whole, as `settings.saveLevel` does.
    SaveLevel(ApprovalLevel),
    /// Take one of Papote's four levels of the target back to Papote's own rows, as
    /// `settings.resetLevel` does.
    ResetLevel(String),
    /// Save the target's Always deny list, whole, as `settings.saveAlwaysDeny` does.
    SaveAlwaysDeny(Vec<Item>),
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
    /// What is changed, and where it counts (this workspace, or the template).
    pub title: String,
    /// What it widens and narrows; never empty.
    pub lines: Vec<Line>,
    /// What applies it.
    pub op: Op,
}

/// A checked change: every name in it exists, and every step differs from what is saved.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Plan {
    /// The steps: the levels, the Always deny list, the sizes, Papote's own permissions, then
    /// the secrets; none: the call changes nothing.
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

/// Plans `change` over the settings `now` (read for the change's target), with the checks of
/// the Settings pages.
///
/// # Errors
/// The text for the model: an unknown level, row, program, host or secret, each with the
/// valid ones; a locked secret store; a list too long.
pub fn plan(now: &SecurityNow, change: &SecurityChange) -> Result<Plan, String> {
    let mut steps = Vec::new();
    let levels = level_steps(now, change, &mut steps)?;
    steps.extend(always_deny_step(now, change)?);
    // A size step is applied after the levels' steps, so it is judged by the levels as they
    // will answer then.
    steps.extend(size_step(now, change, &judged(&levels))?);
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

/// The steps that change levels of the target; answers the levels as they would be after
/// them, which a size change is then judged by.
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
        steps.push(Step {
            area: Area::ApprovalLevels,
            title: format!(
                "Approval level {} (`{}`), {}",
                before.name,
                before.id,
                change.target.counts()
            ),
            lines: level_lines(&before, &after, &now.sizes, &now.declared),
            op,
        });
        if let Some(at) = levels.iter_mut().find(|l| l.id == wanted.id) {
            *at = after;
        }
    }
    Ok(levels)
}

/// The step that saves the target's Always deny list, unless it is that already. An item
/// added narrows (it is refused with no card, whatever a level says); an item removed widens
/// (the levels answer it again).
fn always_deny_step(now: &SecurityNow, change: &SecurityChange) -> Result<Option<Step>, String> {
    let Some(after) = &change.always_deny else {
        return Ok(None);
    };
    if after.len() > MAX_RULES {
        return Err(too_many("the Always deny list has", MAX_RULES));
    }
    if *after == now.always_deny {
        return Ok(None);
    }
    let mut lines: Vec<Line> = Vec::new();
    for item in now.always_deny.iter().filter(|i| !after.contains(i)) {
        lines.push(Line::new(
            Effect::Widens,
            format!("`{item}`: no longer always denied; the levels answer it again"),
        ));
    }
    for item in after.iter().filter(|i| !now.always_deny.contains(i)) {
        lines.push(Line::new(
            Effect::Narrows,
            format!("`{item}`: always denied, with no card, whatever the level says"),
        ));
    }
    if lines.is_empty() {
        lines.push(Line::new(
            Effect::Same,
            "the same items in another order: nothing is answered differently",
        ));
    }
    Ok(Some(Step {
        area: Area::ApprovalLevels,
        title: format!("Always deny, {}", change.target.counts()),
        lines,
        op: Op::SaveAlwaysDeny(after.clone()),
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

/// The levels a size change is judged by, named for the card: each of `levels`, as the steps
/// before the sizes leave them. Judged by their own rows: an Always deny item answers at any
/// size, so a size never moves it.
fn judged(levels: &[ApprovalLevel]) -> Vec<(String, ApprovalLevel)> {
    levels
        .iter()
        .map(|level| (level.name.clone(), level.clone()))
        .collect()
}

#[cfg(test)]
#[path = "security_settings_plan_tests.rs"]
pub(crate) mod tests;
