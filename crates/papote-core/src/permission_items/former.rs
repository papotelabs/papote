//! Papote's rows of its built-in levels as earlier releases shipped them, so a stored copy
//! that was never edited can be told from one the person changed. A workspace is given every
//! level whole when it is made, so a release that changes a preset would otherwise leave every
//! existing workspace on the old rows: the store's migration replaces a copy equal to a former
//! preset with today's ([`super::ApprovalLevel::preset`]) and keeps any other as it is.

use super::level::{ApprovalLevel, Preset, SizeCondition, State};

/// Every former version of Papote's built-in levels that a later release changed, oldest
/// first. Today's presets are not among them.
pub fn former_presets() -> Vec<ApprovalLevel> {
    use SizeCondition::{Any, MediumOrLarge};
    vec![
        // Up to 0.1.17: *Only most important* asked before tools, agents, settings, plugins,
        // pages and hosts; *Never ask* still asked before a host no rule allowed (and on the
        // locked rows, which no stored row holds).
        ApprovalLevel::built(
            Preset::OnlyMostImportant,
            "Asks only before the most important acts.",
            &[
                ("tool:*", MediumOrLarge, false),
                ("agent.call:*", Any, false),
                ("settings.change:*", Any, false),
                ("plugin.add:*", Any, false),
                ("tool.add:*", Any, false),
                ("plugin.grant:*", Any, false),
                ("page:*", Any, false),
                ("network:*", Any, false),
            ],
            State::Allow,
        ),
        ApprovalLevel::built(
            Preset::NeverAsk,
            "Never asks, except before giving a plugin a large permission or letting a command \
             reach a host.",
            &[("network:*", Any, false)],
            State::Allow,
        ),
    ]
}

/// Today's preset for `level` when it is a former version of one, word for word: its id, name,
/// description, rules and Everything else. `None` for an edited copy, a level of the person's
/// own and a preset already current.
pub fn upgraded(level: &ApprovalLevel) -> Option<ApprovalLevel> {
    let preset = Preset::from_id(&level.id)?;
    let current = ApprovalLevel::preset(preset);
    (*level != current && former_presets().contains(level)).then_some(current)
}

#[cfg(test)]
#[allow(clippy::unwrap_used)] // a broken test setup panics: that is a failing test
mod tests {
    use super::*;

    #[test]
    fn a_former_preset_is_upgraded_and_an_edited_one_is_kept() {
        for former in former_presets() {
            let preset = Preset::from_id(&former.id).unwrap();
            assert_ne!(former, ApprovalLevel::preset(preset), "{}", former.id);
            assert_eq!(upgraded(&former), Some(ApprovalLevel::preset(preset)));
            let mut edited = former.clone();
            edited.rules.pop();
            assert_eq!(upgraded(&edited), None, "{}", former.id);
        }
        for preset in Preset::ALL {
            assert_eq!(upgraded(&ApprovalLevel::preset(preset)), None);
        }
    }

    #[test]
    fn todays_only_most_important_is_yesterdays_never_ask_renamed() {
        let former_never = former_presets().pop().unwrap();
        let today = ApprovalLevel::preset(Preset::OnlyMostImportant);
        assert_eq!(today.rules, former_never.rules);
        assert_eq!(today.everything_else, former_never.everything_else);
        assert_eq!(today.description, former_never.description);
    }
}
