//! What a size change asks beyond the row's own item ([`crate::security_settings_probes`]):
//! Papote's sized core tools, the item a grant row gives, the tool a `tool.add` row adds, and
//! grant rows by plugin glob, each at its own sizes; and grant rows whose plugin globs share
//! plugins, said as "may widen".

use super::*;
use crate::permission_items::Preset;

fn item(text: &str) -> Item {
    Item::parse(text).unwrap()
}

fn rule(text: &str, size: SizeCondition, state: State) -> Rule {
    Rule {
        item: item(text),
        size,
        state,
        once_a_turn: false,
    }
}

fn level(rules: Vec<Rule>, everything_else: State) -> ApprovalLevel {
    ApprovalLevel {
        rules,
        everything_else,
        ..ApprovalLevel::preset(Preset::NeverAsk)
    }
}

fn said(lines: &[Line]) -> Vec<String> {
    let lines = lines.iter();
    lines
        .map(|l| format!("{}: {}", l.effect.word(), l.text))
        .collect()
}

/// Whether `lines` hold `line`, said as the card says it; the lines in the failure.
fn has(lines: &[Line], line: &str) {
    let said = said(lines);
    assert!(said.iter().any(|l| l == line), "{line:?} not in {said:#?}");
}

/// The lines of `item`'s row going from `was` to `now` in an otherwise empty table, judged
/// by the one level `Mine`.
fn resized(item_text: &str, (was, now): (Size, Size), mine: ApprovalLevel) -> Vec<Line> {
    let mut before = RiskSizes::empty();
    before.set(item(item_text), was);
    let mut after = before.clone();
    after.set(item(item_text), now);
    let levels = [("Mine".to_owned(), mine)];
    size_lines(
        &before,
        &after,
        &BTreeMap::new(),
        &[item(item_text)],
        &levels,
    )
}

#[test]
fn papotes_sized_core_tools_inside_a_glob_are_asked_at_their_own_sizes() {
    // Removing the only row: `tool:papote.*` stays large (it names large core tools), but
    // `papote.read_conversation` falls back to Papote's medium, and the other acts it names
    // (`papote.ask`) to the kind's small.
    let mut before = RiskSizes::empty();
    before.set(item("tool:papote.*"), Size::Large);
    let after = RiskSizes::empty();
    let (large, medium_up) = (SizeCondition::Large, SizeCondition::MediumOrLarge);
    let custom = level(
        vec![
            rule("tool:papote.*", large, State::Deny),
            rule("tool:papote.*", medium_up, State::Allow),
        ],
        State::Deny,
    );
    let sized = level(vec![rule("tool:*", large, State::Ask)], State::Allow);
    let levels = [("Custom".to_owned(), custom), ("Sized".to_owned(), sized)];
    let glob = [item("tool:papote.*")];
    let lines = size_lines(&before, &after, &BTreeMap::new(), &glob, &levels);
    has(
        &lines,
        "Widens: `tool:papote.*`, its row removed: stays large; \
         `tool:papote.read_conversation`, large → medium: Custom: deny → allow, Sized: ask → \
         allow",
    );
    has(
        &lines,
        "Widens: `tool:papote.*`, its row removed: stays large; the acts it names besides \
         Papote's sized tools, large → small: Sized: ask → allow",
    );
    // A tool Papote keeps large is not said to move.
    let said = said(&lines);
    let set_settings = said
        .iter()
        .any(|l| l.contains("`tool:papote.set_settings`"));
    assert!(!set_settings, "{said:#?}");
}

#[test]
fn the_item_a_grant_row_gives_is_asked_inside_a_resized_glob() {
    // `program:gitpush` follows `program:git*`, and Mine answers docker's grant of it by size.
    let mine = level(
        vec![
            rule(
                "plugin.grant:docker:program:gitpush",
                SizeCondition::MediumOrLarge,
                State::Ask,
            ),
            rule("plugin.grant:docker:*", SizeCondition::Any, State::Allow),
        ],
        State::Deny,
    );
    let lines = resized("program:git*", (Size::Medium, Size::Small), mine);
    has(
        &lines,
        "Widens: `program:git*`: medium → small; `plugin.grant:docker:program:gitpush`, \
         medium → small: Mine: ask → allow",
    );
}

#[test]
fn the_tool_a_tool_add_row_adds_is_asked_inside_a_resized_glob() {
    // Adding `papote.get_settings` is sized as calling it, which `tool:papote.get_*` sizes.
    let mine = level(
        vec![rule(
            "tool.add:papote.get_settings",
            SizeCondition::MediumOrLarge,
            State::Ask,
        )],
        State::Allow,
    );
    let lines = resized("tool:papote.get_*", (Size::Medium, Size::Small), mine);
    has(
        &lines,
        "Widens: `tool:papote.get_*`: medium → small; `tool.add:papote.get_settings`, medium \
         → small: Mine: ask → allow",
    );
}

#[test]
fn a_grant_row_with_a_glob_owner_is_asked_too() {
    let mine = level(
        vec![
            rule(
                "plugin.grant:doc*:program:bash",
                SizeCondition::MediumOrLarge,
                State::Ask,
            ),
            rule("plugin.grant:doc*:*", SizeCondition::Any, State::Allow),
        ],
        State::Deny,
    );
    let lines = resized("program:bash", (Size::Medium, Size::Small), mine);
    has(
        &lines,
        "Widens: `program:bash`: medium → small; `plugin.grant:doc*:program:bash`, medium → \
         small: Mine: ask → allow",
    );
}

#[test]
fn an_item_a_grant_or_tool_add_row_names_in_part_may_widen() {
    // `program:gitpush` is in both `program:*push` and the resized `program:git*`: docker's
    // grant of it goes small, past the row that asks medium-or-large grants.
    let push = level(
        vec![rule(
            "plugin.grant:docker:program:*push",
            SizeCondition::MediumOrLarge,
            State::Ask,
        )],
        State::Allow,
    );
    let lines = resized("program:git*", (Size::Medium, Size::Small), push);
    has(
        &lines,
        "May widen: `program:git*`: medium → small: acts it sizes that a level's row names \
         only in part may be answered differently; the card does not work out which way",
    );
    // `papote.get_settings` is in both `tool.add:papote.*_settings` and `tool:papote.get_*`.
    let add = level(
        vec![rule(
            "tool.add:papote.*_settings",
            SizeCondition::MediumOrLarge,
            State::Ask,
        )],
        State::Allow,
    );
    let lines = resized("tool:papote.get_*", (Size::Medium, Size::Small), add);
    has(
        &lines,
        "May widen: `tool:papote.get_*`: medium → small: acts it sizes that a level's row names \
         only in part may be answered differently; the card does not work out which way",
    );
}
#[test]
fn grant_rows_whose_plugin_globs_share_plugins_may_widen() {
    // `docker` is in both `doc*` and `*ker`: asked at medium it meets the first row (ask), at
    // small the second (allow); each plugin glob asked apart says only "narrows".
    let rows = |first: SizeCondition| {
        level(
            vec![
                rule("plugin.grant:doc*:program:bash", first, State::Ask),
                rule(
                    "plugin.grant:*ker:program:bash",
                    SizeCondition::Any,
                    State::Allow,
                ),
            ],
            State::Deny,
        )
    };
    let medium_up = rows(SizeCondition::MediumOrLarge);
    let lines = resized("program:bash", (Size::Medium, Size::Small), medium_up);
    has(
        &lines,
        "May widen: `program:bash`: medium → small: a plugin both \
         `plugin.grant:doc*:program:bash` and `plugin.grant:*ker:program:bash` name may have \
         its grant answered differently; the card does not work out which way",
    );
    // Rows that admit every size answer `docker` alike at any size.
    let lines = resized(
        "program:bash",
        (Size::Medium, Size::Small),
        rows(SizeCondition::Any),
    );
    let may = lines.iter().any(|l| l.effect == Effect::MayWiden);
    assert!(!may, "{:#?}", said(&lines));
    // Globs that share no plugin, or one that names all of the other's, are asked whole.
    for (a, b) in [("doc*", "git*"), ("do*", "doc*")] {
        let mine = level(
            vec![
                rule(
                    &format!("plugin.grant:{a}:program:bash"),
                    SizeCondition::MediumOrLarge,
                    State::Ask,
                ),
                rule(
                    &format!("plugin.grant:{b}:program:bash"),
                    SizeCondition::Any,
                    State::Allow,
                ),
            ],
            State::Deny,
        );
        let lines = resized("program:bash", (Size::Medium, Size::Small), mine);
        let may = lines.iter().any(|l| l.effect == Effect::MayWiden);
        assert!(!may, "{a} and {b}: {:#?}", said(&lines));
    }
}
