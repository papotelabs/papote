//! The gate card of a `papote.set_security_settings` plan
//! ([`crate::security_settings_plan`]) and the texts that answer the call. The card says
//! plainly, line by line, what **widens** and what **narrows**, and its action line says
//! which of the two the whole change does.

use crate::card_text::cut;
use crate::confirm::{ACTION_MAX, ConfirmSource, ConfirmWhy, ConfirmationData};
use crate::security_settings_effects::Effect;
use crate::security_settings_plan::{Op, Plan, Step};
use crate::security_settings_tool::{Area, SET_SECURITY_SETTINGS};

/// The most lines of one step the card shows; the rest are counted.
pub const MAX_LINES: usize = 30;

/// Whether a line of the plan has this effect.
fn any(plan: &Plan, effect: Effect) -> bool {
    let mut lines = plan.steps.iter().flat_map(|s| &s.lines);
    lines.any(|l| l.effect == effect)
}

/// The gate card's data for a change: each step with what it widens and narrows.
pub fn confirmation(plan: &Plan) -> ConfirmationData {
    let (widens, narrows) = (any(plan, Effect::Widens), any(plan, Effect::Narrows));
    let may = !widens && any(plan, Effect::MayWiden);
    let action = match (widens, may, narrows) {
        (true, _, true) => "Change security settings: widens and narrows what agents may do",
        (true, _, false) => "Change security settings: widens what agents may do",
        (false, true, true) => {
            "Change security settings: may widen, and narrows what agents may do"
        }
        (false, true, false) => "Change security settings: may widen what agents may do",
        (false, false, true) => "Change security settings: narrows what agents may do",
        (false, false, false) => "Change security settings",
    };
    let mut details = String::from(
        "**Widens**: agents and plugins do more without asking the person. **Narrows**: they \
         do less, or are asked more.",
    );
    if any(plan, Effect::MayWiden) {
        details.push_str(
            " **May widen**: the card cannot tell which way these acts go; read them as \
             widening.",
        );
    }
    details.push('\n');
    for step in &plan.steps {
        details.push_str(&format!("\n**{}**\n\n", step.title));
        for line in step.lines.iter().take(MAX_LINES) {
            details.push_str(&format!("- **{}**: {}\n", line.effect.word(), line.text));
        }
        if step.lines.len() > MAX_LINES {
            let more = step.lines.len() - MAX_LINES;
            details.push_str(&format!("- … and {more} more\n"));
        }
    }
    // Reach is what the card is about; a secret removed alone is the one that is not put back.
    let removes = |s: &Step| matches!(s.op, Op::RemoveSecret { .. });
    let why = if !widens && !may && plan.steps.iter().all(removes) {
        ConfirmWhy::HardToUndo
    } else {
        ConfirmWhy::GrantsReach
    };
    let mut data = ConfirmationData::of(ConfirmSource::Gate, cut(action, ACTION_MAX), details, why);
    data.tool = Some(SET_SECURITY_SETTINGS.into());
    data
}

/// Every line of the plan as the card words it, uncut, each with the title of its step (which
/// names the level, and whether it is the workspace's change of it): what a confirmation of
/// the card covers when the call resumes. The card itself counts the lines past
/// [`MAX_LINES`]; these never are.
pub fn plan_lines(plan: &Plan) -> Vec<(String, String)> {
    let steps = plan.steps.iter();
    steps
        .flat_map(|step| {
            let line = |l: &crate::security_settings_effects::Line| {
                (
                    step.title.clone(),
                    format!("{}: {}", l.effect.word(), l.text),
                )
            };
            step.lines.iter().map(line)
        })
        .collect()
}

/// The result of a call that changes nothing.
pub const UNCHANGED: &str = "Nothing to change: the security settings are already these.";

/// The words of the areas `denied`, for the refusal of a level that denies them.
pub fn denied_text(denied: &[Area]) -> String {
    let areas: Vec<&str> = denied.iter().map(|a| a.as_str()).collect();
    format!(
        "refused by the agent's approval level: it may not change the {} security settings. \
         Only the person can change them, in Settings.",
        areas.join(" and ")
    )
}

fn worded(steps: &[Step]) -> String {
    let list: Vec<String> = steps
        .iter()
        .map(|s| {
            let lines: Vec<String> = s
                .lines
                .iter()
                .take(MAX_LINES)
                .map(|l| format!("{} ({})", l.text, l.effect.word().to_lowercase()))
                .collect();
            format!("{}: {}", s.title, lines.join("; "))
        })
        .collect();
    list.join(". ")
}

/// The result of an applied change: what changed, and who let it through: the person on the
/// card (`asked`), or a conversation whose level never asks.
pub fn changed_text(plan: &Plan, asked: bool) -> String {
    let who = if asked {
        "confirmed by the person"
    } else {
        "not asked: this conversation's approval level never asks"
    };
    let mut text = format!("Security settings changed, {who}. {}.", worded(&plan.steps));
    if plan
        .steps
        .iter()
        .any(|s| matches!(s.area, Area::ApprovalLevels | Area::RiskSizes))
    {
        text.push_str(
            " A turn running now in another conversation keeps the level and the sizes it \
             started with.",
        );
    }
    text
}

/// The error result of a change whose step `failed` (an index of `plan.steps`) was refused
/// with `why`: the steps before it were applied and stay, the rest were not tried.
pub fn failed_text(plan: &Plan, failed: usize, why: &str) -> String {
    let (applied, rest) = plan.steps.split_at(failed.min(plan.steps.len()));
    let name = rest.first().map_or("The change", |s| s.title.as_str());
    let why = why.trim_end_matches('.');
    let mut text = format!("{name} was not changed: {why}.");
    if applied.is_empty() {
        text.push_str(" Nothing was changed.");
    } else {
        text.push_str(&format!(" Changed before it: {}.", worded(applied)));
    }
    if rest.len() > 1 {
        let names: Vec<&str> = rest.iter().skip(1).map(|s| s.title.as_str()).collect();
        text.push_str(&format!(" Not tried: {}.", names.join("; ")));
    }
    text
}

#[cfg(test)]
#[path = "security_settings_card_tests.rs"]
mod tests;
