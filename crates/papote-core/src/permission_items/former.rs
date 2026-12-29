//! Papote's rows of its built-in levels as earlier releases shipped them, so a stored copy
//! that was never edited can be told from one the person changed. A workspace is given every
//! level whole when it is made, so a release that changes a preset would otherwise leave every
//! existing workspace on the old rows: the store's migration replaces a copy equal to a former
//! preset, or one with only **Always allow**'s rows added on top ([`upgraded`]), with today's
//! ([`super::ApprovalLevel::preset`]) and keeps any other as it is. A level 0.1.17 asked on
//! only through its locked rows gets them as rules of its own ([`with_locked_rows`]).

use super::level::{ApprovalLevel, Preset, Rule, SizeCondition, State};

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

/// Today's preset for `level` when it is a former version of one: its id, name, description
/// and Everything else word for word, and its rules either word for word or behind Allow rows
/// added on top. Those rows are what **Always allow** on a card writes (a row at the top of
/// the level), so a level that holds them was answered, never edited: most people who ever
/// pressed the button are in that state. The rows are the person's and are kept on top of
/// today's rules, where they still win; they are left out where today's preset allows
/// everything (*Never ask*: no rule, Everything else Allow), since an Allow row changes no
/// answer there and the level would no longer equal the preset.
///
/// `None` for an edited copy (a row added that is Ask or Deny, or below the top; a row
/// removed, changed or moved; a changed field), a level of the person's own and a preset
/// already current, with or without such rows.
pub fn upgraded(level: &ApprovalLevel) -> Option<ApprovalLevel> {
    let preset = Preset::from_id(&level.id)?;
    let mut current = ApprovalLevel::preset(preset);
    if *level == current {
        return None;
    }
    let added = former_presets()
        .iter()
        .find_map(|former| added_allows(level, former))?;
    if !allows_everything(&current) {
        current.rules.splice(0..0, added.iter().cloned());
    }
    Some(current)
}

/// `level` with the locked rows ([`super::locked_rules`]) put first as rules of its own, when
/// it has no Ask row ([`ApprovalLevel::never_asks`]) and is not today's *Never ask* word for
/// word; `None` to keep it as it is.
///
/// Up to 0.1.17 the locked rows asked on every level. Since then they apply only to a level
/// that has an Ask row, so a level edited in 0.1.17 to ask nothing (the `network:*` row of
/// *Never ask* set to Allow or Deny, or removed; a level of the person's own with no Ask row)
/// would stop asking before a large grant, deleting a workspace and a large tool, and before
/// Papote's own cards. With these rows it asks before them again, as it did. A level made on
/// a beta to ask nothing on purpose cannot be told apart: it gets them too, since asking about
/// three rare acts is the safe side. A level that has them is then no longer quiet, so a second
/// pass keeps it.
pub fn with_locked_rows(level: &ApprovalLevel) -> Option<ApprovalLevel> {
    if !level.never_asks() || *level == ApprovalLevel::preset(Preset::NeverAsk) {
        return None;
    }
    let mut asking = level.clone();
    asking.rules.splice(0..0, super::locked_rules());
    Some(asking)
}

/// The rows of `level` above those of `former`, when `level` is `former` with only Allow rows
/// added on top (none: `former` itself). `None` when it differs in any other way.
fn added_allows<'a>(level: &'a ApprovalLevel, former: &ApprovalLevel) -> Option<&'a [Rule]> {
    let same_fields = level.id == former.id
        && level.name == former.name
        && level.description == former.description
        && level.everything_else == former.everything_else;
    let (added, kept) = level
        .rules
        .split_at_checked(level.rules.len().checked_sub(former.rules.len())?)?;
    (same_fields && kept == former.rules && added.iter().all(|r| r.state == State::Allow))
        .then_some(added)
}

/// Whether every row of `level` allows: no act gets another answer from it, whatever Allow
/// rows are added.
fn allows_everything(level: &ApprovalLevel) -> bool {
    level.everything_else == State::Allow && level.rules.iter().all(|r| r.state == State::Allow)
}

#[cfg(test)]
#[allow(clippy::unwrap_used)] // a broken test setup panics: that is a failing test
mod tests {
    use super::super::item::Item;
    use super::*;

    /// `former` with a row of `state` for each of `hosts` added on top, as **Always allow**
    /// adds one (Allow).
    fn with_on_top(former: &ApprovalLevel, hosts: &[&str], state: State) -> ApprovalLevel {
        let mut level = former.clone();
        let rows = hosts.iter().map(|host| Rule {
            item: Item::parse(&format!("network:{host}")).unwrap(),
            size: SizeCondition::Any,
            state,
            once_a_turn: false,
        });
        level.rules.splice(0..0, rows);
        level
    }

    const HOSTS: [&str; 2] = ["https://index.crates.io", "https://github.com"];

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
    fn a_former_never_ask_with_allow_rows_on_top_becomes_todays_without_them() {
        let former_never = former_presets().pop().unwrap();
        let answered = with_on_top(&former_never, &HOSTS, State::Allow);
        let today = upgraded(&answered).unwrap();
        assert_eq!(today, ApprovalLevel::preset(Preset::NeverAsk));
        assert!(today.never_asks());
    }

    #[test]
    fn a_former_only_most_important_keeps_its_allow_rows_on_top_of_todays() {
        let former = former_presets().remove(0);
        let today = upgraded(&with_on_top(&former, &HOSTS, State::Allow)).unwrap();
        let preset = ApprovalLevel::preset(Preset::OnlyMostImportant);
        assert_eq!(today, with_on_top(&preset, &HOSTS, State::Allow));
        // Already current: a second pass leaves it alone.
        assert_eq!(upgraded(&today), None);
    }

    #[test]
    fn a_row_added_that_is_not_an_allow_on_top_means_edited() {
        for former in former_presets() {
            for state in [State::Ask, State::Deny] {
                let edited = with_on_top(&former, &HOSTS[..1], state);
                assert_eq!(upgraded(&edited), None, "{} {state:?}", former.id);
                // Below an Allow row too: every added row must allow.
                let mixed = with_on_top(&edited, &HOSTS[1..], State::Allow);
                assert_eq!(upgraded(&mixed), None, "{} {state:?}", former.id);
            }
            let mut below = with_on_top(&former, &HOSTS[..1], State::Allow);
            below.rules.rotate_left(1);
            assert_eq!(upgraded(&below), None, "{}: added at the end", former.id);
            let mut renamed = with_on_top(&former, &HOSTS, State::Allow);
            renamed.name.push('!');
            assert_eq!(upgraded(&renamed), None, "{}: renamed", former.id);
            let mut other_else = with_on_top(&former, &HOSTS, State::Allow);
            other_else.everything_else = State::Ask;
            assert_eq!(upgraded(&other_else), None, "{}", former.id);
            let mut shorter = with_on_top(&former, &HOSTS, State::Allow);
            shorter.rules.pop();
            assert_eq!(upgraded(&shorter), None, "{}: a row removed", former.id);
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
