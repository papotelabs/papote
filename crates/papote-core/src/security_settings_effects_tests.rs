//! What the card's lines say where a whole-row probe is not enough: "once a turn" asks less
//! than a plain Ask, glob rows that share acts without one covering the other are said as "may
//! widen", and a size change is judged by what each level answers before and after it.

use super::*;
use crate::permission_items::{Preset, RiskSizes, Rule};

fn item(text: &str) -> Item {
    Item::parse(text).unwrap()
}

fn rule(text: &str, size: SizeCondition, state: State, once: bool) -> Rule {
    Rule {
        item: item(text),
        size,
        state,
        once_a_turn: once,
    }
}

/// A level of these `rules`, then a row that asks about an act no test names: a level that asks
/// at all, so the locked rows answer as they do on every such level.
fn level(mut rules: Vec<Rule>, everything_else: State) -> ApprovalLevel {
    rules.push(rule(
        "capability:terminal",
        SizeCondition::Any,
        State::Ask,
        false,
    ));
    ApprovalLevel {
        rules,
        everything_else,
        ..ApprovalLevel::preset(Preset::OnlyMostImportant)
    }
}

fn said(lines: &[Line]) -> Vec<String> {
    let lines = lines.iter();
    lines
        .map(|l| format!("{}: {}", l.effect.word(), l.text))
        .collect()
}

fn lines_of(before: &ApprovalLevel, after: &ApprovalLevel) -> Vec<String> {
    said(&level_lines(
        before,
        after,
        &RiskSizes::shipped(),
        &BTreeMap::new(),
    ))
}

#[test]
fn once_a_turn_is_compared_with_the_state() {
    let any = SizeCondition::Any;
    let plain = level(
        vec![rule("program:bash", any, State::Ask, false)],
        State::Allow,
    );
    let once = level(
        vec![rule("program:bash", any, State::Ask, true)],
        State::Allow,
    );
    assert_eq!(
        lines_of(&plain, &once),
        ["Widens: `program:bash` (large): ask → ask, once a turn"]
    );
    assert_eq!(
        lines_of(&once, &plain),
        ["Narrows: `program:bash` (large): ask, once a turn → ask"]
    );
    // Once a turn is below Allow and above a plain Ask.
    let allow = level(
        vec![rule("program:bash", any, State::Allow, false)],
        State::Allow,
    );
    assert_eq!(
        lines_of(&once, &allow),
        ["Widens: `program:bash` (large): ask, once a turn → allow"]
    );
}

#[test]
fn glob_rows_sharing_acts_are_said_as_may_widen_never_no_effect() {
    let any = SizeCondition::Any;
    let deny_b = rule("program:*b", any, State::Deny, false);
    let allow_a = rule("program:a*", any, State::Allow, false);
    // `program:ab` is denied before and allowed after; no whole-row probe sees it.
    let before = level(vec![deny_b.clone(), allow_a.clone()], State::Ask);
    let after = level(vec![allow_a.clone(), deny_b.clone()], State::Ask);
    assert_eq!(
        lines_of(&before, &after),
        [
            "May widen: acts that both `program:*b` and `program:a*` name: their rows change, so \
          these may be answered differently; the card does not work out which way"
        ]
    );
    // Rows that never share an act, or that answer alike, say nothing of the kind.
    let allow_c = rule("program:c*d", any, State::Allow, false);
    let before = level(vec![deny_b.clone(), allow_c.clone()], State::Ask);
    let after = level(vec![allow_c, deny_b.clone()], State::Ask);
    assert_eq!(
        lines_of(&before, &after),
        ["No effect: the rows change, but no act they name is answered differently"]
    );
    let deny_a = rule("program:a*", any, State::Deny, false);
    let before = level(vec![deny_b.clone(), deny_a.clone()], State::Ask);
    let after = level(vec![deny_a, deny_b], State::Ask);
    assert_eq!(
        lines_of(&before, &after),
        ["No effect: the rows change, but no act they name is answered differently"]
    );
}

#[test]
fn items_overlap_only_where_an_act_could_match_both() {
    let meet = |a: &str, b: &str| item(a).may_overlap(&item(b));
    assert!(meet("program:a*", "program:*b"));
    assert!(meet("program:*", "program:git"));
    assert!(!meet("program:a*", "program:b*"));
    assert!(!meet("program:a*x", "program:a*y"));
    assert!(!meet("program:a*", "tool:a*"));
    assert!(!meet("network:https://*.a.com", "network:https://*.b.com"));
    assert!(!meet("network:https://*.a.com", "network:http://*.a.com"));
}

#[test]
fn a_size_change_is_judged_by_what_each_level_answers() {
    let large = SizeCondition::Large;
    // The same size change widens one level and narrows the other.
    let asks_large = level(
        vec![rule("program:*", large, State::Ask, true)],
        State::Allow,
    );
    let allows_large = level(
        vec![rule("program:*", large, State::Allow, false)],
        State::Deny,
    );
    let levels = [
        ("Asks".to_owned(), asks_large),
        ("Allows".to_owned(), allows_large),
        (
            "Only most important".to_owned(),
            ApprovalLevel::preset(Preset::OnlyMostImportant),
        ),
        // It never asks: no locked row, so the size of a grant changes nothing there.
        (
            "Never ask".to_owned(),
            ApprovalLevel::preset(Preset::NeverAsk),
        ),
    ];
    let before = RiskSizes::shipped();
    let mut after = before.clone();
    after.set(item("program:bash"), Size::Small);
    let lines = size_lines(
        &before,
        &after,
        &BTreeMap::new(),
        &[item("program:bash")],
        &levels,
    );
    assert_eq!(
        said(&lines),
        [
            "Widens: `program:bash`: large → small; Asks: ask, once a turn → allow",
            "Narrows: `program:bash`: large → small; Allows: allow → deny",
            // Granting it is judged at its size too, past the locked `plugin.grant:*` · large.
            "Widens: `program:bash`: large → small; `plugin.grant:*:program:bash`, large → \
             small: Asks: ask → allow, Only most important: ask → allow",
            "Narrows: `program:bash`: large → small; `plugin.grant:*:program:bash`, large → \
             small: Allows: ask → deny",
        ]
    );
    // A level that answers both sizes alike: no effect, said as such, not as a widening.
    let alike = [("Alike".to_owned(), level(Vec::new(), State::Ask))];
    let lines = size_lines(
        &before,
        &after,
        &BTreeMap::new(),
        &[item("program:bash")],
        &alike,
    );
    assert_eq!(
        said(&lines),
        ["No effect: `program:bash`: large → small; no level answers it differently"]
    );
}

/// A level that allows large programs and denies the rest, named `Mine`.
fn allows_large(item_text: &str) -> [(String, ApprovalLevel); 1] {
    let allow = rule(item_text, SizeCondition::Large, State::Allow, false);
    [("Mine".to_owned(), level(vec![allow], State::Deny))]
}

#[test]
fn a_glob_row_that_keeps_its_own_size_may_still_resize_the_acts_it_names() {
    // A bare `program:*` row sizes only globs: `program:gitpush` is medium (the kind's size)
    // until a `program:git*` row makes it large, though `program:git*` itself stays large.
    let mut before = RiskSizes::empty();
    before.set(item("program:*"), Size::Large);
    let mut after = before.clone();
    after.set(item("program:git*"), Size::Large);
    let lines = size_lines(
        &before,
        &after,
        &BTreeMap::new(),
        &[item("program:git*")],
        &allows_large("program:*"),
    );
    assert_eq!(
        said(&lines),
        [
            "Widens: `program:git*`, a new row: stays large; the acts it names, medium → large: \
             Mine: deny → allow",
            "Widens: `program:git*`, a new row: stays large; `plugin.grant:*:program:git*`, \
             medium → large: Mine: deny → ask",
        ]
    );
}

#[test]
fn a_level_row_inside_a_resized_glob_is_asked_at_its_own_sizes() {
    let mut before = RiskSizes::empty();
    before.set(item("program:git*"), Size::Medium);
    let mut after = before.clone();
    after.set(item("program:git*"), Size::Large);
    let lines = size_lines(
        &before,
        &after,
        &BTreeMap::new(),
        &[item("program:git*")],
        &allows_large("program:gitpush"),
    );
    assert_eq!(
        said(&lines),
        [
            "Widens: `program:git*`: medium → large; `program:gitpush`, medium → large: Mine: \
             deny → allow",
            "Widens: `program:git*`: medium → large; `plugin.grant:*:program:git*`, medium → \
             large: Mine: deny → ask",
            "Widens: `program:git*`: medium → large; `plugin.grant:*:program:gitpush`, medium \
             → large: Mine: deny → ask",
        ]
    );
}

#[test]
fn acts_sized_after_the_item_are_asked_too() {
    let any = SizeCondition::Any;
    // Mine calls and adds every tool at any size: only the locked `tool.add:*` · large asks.
    let mine = level(
        vec![
            rule("tool:*", any, State::Allow, false),
            rule("tool.add:*", any, State::Allow, false),
        ],
        State::Deny,
    );
    let mut before = RiskSizes::empty();
    before.set(item("tool:demo.x"), Size::Large);
    let mut after = RiskSizes::empty();
    after.set(item("tool:demo.x"), Size::Small);
    let tool = [item("tool:demo.x")];
    let levels = [("Mine".to_owned(), mine)];
    let lines = size_lines(&before, &after, &BTreeMap::new(), &tool, &levels);
    assert_eq!(
        said(&lines),
        [
            "Widens: `tool:demo.x`: large → small; `tool.add:demo.x`, large → small: Mine: ask → \
          allow"
        ]
    );

    // Granting `program:bash` is judged at its size: Mine grants anything to docker, and only
    // the locked `plugin.grant:*` · large asks.
    let mine = level(
        vec![rule("plugin.grant:docker:*", any, State::Allow, false)],
        State::Deny,
    );
    let before = RiskSizes::shipped();
    let mut after = before.clone();
    after.set(item("program:bash"), Size::Small);
    let bash = [item("program:bash")];
    let levels = [("Mine".to_owned(), mine)];
    let lines = size_lines(&before, &after, &BTreeMap::new(), &bash, &levels);
    assert_eq!(
        said(&lines),
        [
            // Any other plugin: no row grants it, so a small item is denied.
            "Narrows: `program:bash`: large → small; `plugin.grant:*:program:bash`, large → \
             small: Mine: ask → deny",
            "Widens: `program:bash`: large → small; `plugin.grant:docker:program:bash`, large → \
             small: Mine: ask → allow",
        ]
    );
}

#[test]
fn a_glob_row_sharing_acts_with_another_row_may_widen() {
    // `program:gitpush` is in both `program:*push*` and the new `program:gitp*`: which one
    // sizes it is not worked out, and Mine answers programs by size.
    let mut before = RiskSizes::empty();
    before.set(item("program:g*"), Size::Medium);
    before.set(item("program:*push*"), Size::Small);
    let mut after = before.clone();
    after.set(item("program:gitp*"), Size::Large);
    let medium_up = SizeCondition::MediumOrLarge;
    let mine = level(
        vec![rule("program:*", medium_up, State::Allow, false)],
        State::Deny,
    );
    let levels = [("Mine".to_owned(), mine)];
    let glob = [item("program:gitp*")];
    let lines = size_lines(&before, &after, &BTreeMap::new(), &glob, &levels);
    assert!(
        lines.iter().any(|l| l.effect == Effect::MayWiden
            && l.text.contains("another row of the table sizes in part")),
        "{:?}",
        said(&lines)
    );
    // A level that answers every size alike cannot be moved by it.
    let alike = [("Alike".to_owned(), level(Vec::new(), State::Ask))];
    let lines = size_lines(&before, &after, &BTreeMap::new(), &glob, &alike);
    assert!(
        lines.iter().all(|l| l.effect != Effect::MayWiden),
        "{:?}",
        said(&lines)
    );
}

#[test]
fn a_glob_row_that_resizes_nothing_has_no_effect() {
    // `program:git*` is sized large by the bare row, and so is every act under it now: the
    // new row changes no size.
    let mut before = RiskSizes::empty();
    before.set(item("program:*"), Size::Large);
    before.set(item("program:g*"), Size::Large);
    let mut after = before.clone();
    after.set(item("program:git*"), Size::Large);
    let lines = size_lines(
        &before,
        &after,
        &BTreeMap::new(),
        &[item("program:git*")],
        &allows_large("program:gitpush"),
    );
    assert_eq!(
        said(&lines),
        ["No effect: `program:git*`, a new row: stays large"]
    );
}
