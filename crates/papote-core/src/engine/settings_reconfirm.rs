//! A settings call the person confirmed (`papote.set_security_settings`,
//! `papote.set_global_settings`, `papote.set_agent_defaults`) is planned again when its turn
//! resumes: the settings may have changed while the card waited. The confirmation holds only
//! for what its card showed: a fresh plan that adds or changes a line of the card (a step now
//! needed, a value now different, another provider resolved) is shown on a new card for the
//! whole fresh plan instead of being applied. A plan that only drops lines (steps already
//! satisfied) proceeds.

use super::Engine;
use super::drive::Run;
use super::tools::ToolStep;
use crate::card::{Card, CardBody};
use crate::card_text::shown;
use crate::confirm::{self, ConfirmationData};
use crate::ids::ToolCallId;
use std::collections::HashSet;

impl Engine {
    /// `None` when the confirmed `card` showed every line of `fresh`, the card of the call
    /// planned again: the call applies its fresh plan. Otherwise the new card of `fresh` for
    /// the call `id`, which waits for the person again.
    pub(super) fn reconfirm(
        &self,
        run: &Run,
        id: &ToolCallId,
        card: &Card,
        fresh: ConfirmationData,
    ) -> Option<ToolStep> {
        let fresh = shown(fresh);
        if let CardBody::Confirmation(seen) = &card.body
            && covers(seen, &fresh)
        {
            return None;
        }
        let text = confirm::fallback(&fresh);
        let again = self.new_card(
            &run.turn,
            Some(id.clone()),
            CardBody::Confirmation(fresh),
            text,
        );
        Some(ToolStep::Show(Box::new(again)))
    }
}

/// Whether the card `seen` showed every line of `fresh` (both as stored, made visible and
/// cut): the same tool, and no line of `fresh`'s details that `seen`'s lacked. The action line
/// is not compared: it sums up the steps, and dropping one may change it.
fn covers(seen: &ConfirmationData, fresh: &ConfirmationData) -> bool {
    let lines: HashSet<&str> = seen.details.lines().map(str::trim).collect();
    seen.tool == fresh.tool
        && fresh
            .details
            .lines()
            .map(str::trim)
            .filter(|line| !line.is_empty())
            .all(|line| lines.contains(line))
}

#[cfg(test)]
mod tests {
    use super::covers;
    use crate::confirm::{ConfirmSource, ConfirmWhy, ConfirmationData};

    fn data(tool: &str, details: &str) -> ConfirmationData {
        let mut data = ConfirmationData::of(
            ConfirmSource::Gate,
            "Change".into(),
            details.into(),
            ConfirmWhy::OutsideWorkspace,
        );
        data.tool = Some(tool.into());
        data
    }

    #[test]
    fn a_card_covers_its_own_lines_and_fewer_but_not_a_new_or_changed_one() {
        let seen = data("t", "Head\n\n| a | off | on |\n| b | on | off |\n");
        assert!(covers(&seen, &seen));
        assert!(covers(&seen, &data("t", "Head\n\n| b | on | off |\n")));
        assert!(!covers(&seen, &data("t", "Head\n\n| c | off | on |\n")));
        assert!(!covers(&seen, &data("t", "Head\n\n| a | off | maybe |\n")));
        assert!(!covers(&seen, &data("u", "Head\n")));
    }
}
