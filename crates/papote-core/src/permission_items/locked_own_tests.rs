//! A level that holds the locked rows as rules of its own (database step 40 gives them to a
//! level of 0.1.17 that had no Ask row): those rules are what makes the locked rows apply, so
//! the editor never calls them "Never used".

use super::*;

fn rule(item: &str, state: State) -> Rule {
    Rule {
        item: Item::parse(item).unwrap(),
        size: SizeCondition::Any,
        state,
        once_a_turn: false,
    }
}

/// The locked rows as rules of its own, then `rest`, Everything else `everything_else`.
fn upgraded(rest: Vec<Rule>, everything_else: State) -> ApprovalLevel {
    let mut rules = locked_rules();
    rules.extend(rest);
    ApprovalLevel {
        id: "never".into(),
        name: "Never ask".into(),
        description: String::new(),
        rules,
        everything_else,
    }
}

fn reported(level: &ApprovalLevel, always_deny: &[Item]) -> Vec<(usize, Matched)> {
    level
        .never_used(always_deny, &RiskSizes::shipped())
        .into_iter()
        .map(|n| (n.rule, n.covered_by))
        .collect()
}

#[test]
fn the_only_ask_rows_are_not_reported_under_the_locked_rows_they_bring() {
    let level = upgraded(vec![rule("network:*", State::Allow)], State::Allow);
    assert!(!level.never_asks());
    assert_eq!(reported(&level, &[]), Vec::new());
    // Nor under an Always deny item, which the locked rows answer before.
    let denied = [Item::parse("workspace.delete:*").unwrap()];
    assert_eq!(reported(&level, &denied), Vec::new());
    // A rule another rule covers is still reported.
    let level = upgraded(
        vec![
            rule("program:*", State::Deny),
            rule("program:rm", State::Deny),
        ],
        State::Deny,
    );
    assert_eq!(reported(&level, &[]), [(4, Matched::Rule(3))]);
}

#[test]
fn an_ask_row_hidden_by_another_row_leaves_the_copies_unreported() {
    // `program:bash` never asks under the Deny above it: removing it, as the editor says, must
    // still leave a level that asks, so the copies are not reported with it.
    let level = upgraded(
        vec![
            rule("program:*", State::Deny),
            rule("program:bash", State::Ask),
        ],
        State::Allow,
    );
    assert_eq!(reported(&level, &[]), [(4, Matched::Rule(3))]);
    // Nor when an Always deny item hides it.
    let level = upgraded(vec![rule("program:bash", State::Ask)], State::Allow);
    let denied = [Item::parse("program:*").unwrap()];
    assert_eq!(reported(&level, &denied), [(3, Matched::AlwaysDeny(0))]);
}

#[test]
fn with_another_ask_row_the_locked_rows_cover_them_as_before() {
    let locked = [
        (0, Matched::Locked(0)),
        (1, Matched::Locked(1)),
        (2, Matched::Locked(2)),
    ];
    let level = upgraded(vec![rule("program:bash", State::Ask)], State::Allow);
    assert_eq!(reported(&level, &[]), locked);
    // Everything else asks: the locked rows apply whatever the rules are.
    let level = upgraded(Vec::new(), State::Ask);
    assert_eq!(reported(&level, &[]), locked);
}
