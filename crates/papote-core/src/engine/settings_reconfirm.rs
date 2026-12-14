//! A settings call the person confirmed (`papote.set_security_settings`,
//! `papote.set_global_settings`, `papote.set_agent_defaults`) is planned again when its turn
//! resumes: the settings may have changed while the card waited. The confirmation holds only
//! for the plan behind its card: a fresh plan that adds or changes a line (a step now needed,
//! a value now different, another provider resolved) is shown on a new card for the whole
//! fresh plan instead of being applied. A plan that only drops lines (steps already
//! satisfied) proceeds.
//!
//! The comparison is of the whole plan, not of the card's text: a card cuts what it shows (a
//! step's lines past the most it shows are counted, its details past their bound are cut), so
//! a hidden line could change while the text stays the same. Each line is also bound to the
//! section it stands in (the level, or the workspace's change of it, that a step names): the
//! same effect under another level is another line. The plans are kept in memory, by card
//! ([`ShownPlans`]): a card whose plan is no longer known (the server restarted while it
//! waited) is never taken as covering, and the fresh plan is asked again.

use super::Engine;
use super::drive::Run;
use super::tools::ToolStep;
use crate::card::{Card, CardBody};
use crate::confirm::{self, ConfirmationData};
use crate::ids::{CardId, ToolCallId};
use std::collections::{HashSet, VecDeque};
use std::sync::Mutex;

/// A plan as the confirmation covers it: each line with the section it stands in, every line,
/// uncut.
pub(super) type PlanLines = Vec<(String, String)>;

/// How many shown plans are kept; an older one is forgotten, and its card, if confirmed, asks
/// again.
const KEPT: usize = 64;

/// The plans behind the settings cards shown in this run of the server, by card, the newest
/// last. In memory: a card outlives a restart, its plan does not.
#[derive(Default)]
pub(super) struct ShownPlans(Mutex<VecDeque<(CardId, PlanLines)>>);

impl ShownPlans {
    fn keep(&self, card: CardId, lines: PlanLines) {
        let mut kept = self.0.lock().unwrap_or_else(|p| p.into_inner());
        if kept.len() >= KEPT {
            kept.pop_front();
        }
        kept.push_back((card, lines));
    }

    fn take(&self, card: &CardId) -> Option<PlanLines> {
        let mut kept = self.0.lock().unwrap_or_else(|p| p.into_inner());
        let at = kept.iter().position(|(id, _)| id == card)?;
        kept.remove(at).map(|(_, lines)| lines)
    }
}

/// The lines of a card's details as written, uncut: each line under the last heading alone on
/// its line (`**…**`) before it, or under none. For a card whose details hold the whole plan
/// (the global settings, an agent's defaults); the security settings, whose card counts what
/// it does not show, give their plan's lines themselves.
pub(super) fn details_lines(details: &str) -> PlanLines {
    let mut section = String::new();
    let mut lines = Vec::new();
    for line in details.lines().map(str::trim).filter(|l| !l.is_empty()) {
        let heading = line.len() > 4 && line.starts_with("**") && line.ends_with("**");
        if heading {
            section = line.to_owned();
        } else {
            lines.push((section.clone(), line.to_owned()));
        }
    }
    lines
}

impl Engine {
    /// Shows the gate's card `data` for the settings call `id`, keeping `lines`, the whole plan
    /// behind it, for when the call resumes ([`Engine::reconfirm`]).
    pub(super) fn show_settings_card(
        &self,
        run: &Run,
        id: &ToolCallId,
        data: ConfirmationData,
        lines: PlanLines,
    ) -> ToolStep {
        let text = confirm::fallback(&data);
        let card = self.new_card(
            &run.turn,
            Some(id.clone()),
            CardBody::Confirmation(data),
            text,
        );
        self.shown_plans.keep(card.id.clone(), lines);
        ToolStep::Show(Box::new(card))
    }

    /// `None` when the plan behind the confirmed `card` had every line of `fresh_lines`, the
    /// call planned again: the call applies its fresh plan. Otherwise the new card `fresh` for
    /// the call `id`, which waits for the person again.
    pub(super) fn reconfirm(
        &self,
        run: &Run,
        id: &ToolCallId,
        card: &Card,
        fresh: ConfirmationData,
        fresh_lines: PlanLines,
    ) -> Option<ToolStep> {
        let seen = self.shown_plans.take(&card.id);
        if let CardBody::Confirmation(shown) = &card.body
            && shown.tool == fresh.tool
            && seen.is_some_and(|seen| covers(&seen, &fresh_lines))
        {
            return None;
        }
        Some(self.show_settings_card(run, id, fresh, fresh_lines))
    }
}

/// Whether the plan `seen` had every line of `fresh`, each in the same section.
fn covers(seen: &PlanLines, fresh: &PlanLines) -> bool {
    let seen: HashSet<(&str, &str)> = seen.iter().map(|(s, l)| (s.as_str(), l.as_str())).collect();
    fresh
        .iter()
        .all(|(s, l)| seen.contains(&(s.as_str(), l.as_str())))
}

#[cfg(test)]
#[allow(clippy::unwrap_used)] // a broken test setup panics: that is a failing test
mod tests {
    use super::*;

    fn lines(pairs: &[(&str, &str)]) -> PlanLines {
        let owned = pairs
            .iter()
            .map(|(s, l)| ((*s).to_owned(), (*l).to_owned()));
        owned.collect()
    }

    #[test]
    fn a_plan_covers_its_own_lines_and_fewer_but_not_a_new_or_changed_one() {
        let seen = lines(&[("", "| a | off | on |"), ("", "| b | on | off |")]);
        assert!(covers(&seen, &seen));
        assert!(covers(&seen, &lines(&[("", "| b | on | off |")])));
        assert!(!covers(&seen, &lines(&[("", "| c | off | on |")])));
        assert!(!covers(&seen, &lines(&[("", "| a | off | maybe |")])));
    }

    #[test]
    fn a_line_is_covered_only_in_its_own_section() {
        let seen = lines(&[("Level a", "Widens: `program:x`: ask → allow")]);
        let moved = lines(&[("Level b", "Widens: `program:x`: ask → allow")]);
        assert!(!covers(&seen, &moved));
    }

    #[test]
    fn details_bind_each_line_to_the_heading_above_it() {
        let details = "Intro\n\n**Level a**\n\n- one\n- two\n\n**Level b**\n\n- one\n";
        assert_eq!(
            details_lines(details),
            lines(&[
                ("", "Intro"),
                ("**Level a**", "- one"),
                ("**Level a**", "- two"),
                ("**Level b**", "- one"),
            ])
        );
    }

    #[test]
    fn a_plan_is_kept_until_taken_and_the_oldest_goes_first() {
        let plans = ShownPlans::default();
        let id = |n: usize| CardId::parse(&format!("k_{n:026}")).unwrap();
        for n in 0..=KEPT {
            plans.keep(id(n), lines(&[("", "x")]));
        }
        assert_eq!(plans.take(&id(0)), None, "forgotten past the bound");
        assert_eq!(plans.take(&id(KEPT)), Some(lines(&[("", "x")])));
        assert_eq!(plans.take(&id(KEPT)), None, "taken once");
    }
}
