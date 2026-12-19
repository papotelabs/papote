//! Tests of a level that never asks ([`ApprovalLevel::never_asks`]): no locked row applies to
//! it, only a Deny refuses, and one Ask row is enough to bring the locked rows back.

use super::*;

fn decide(level: &ApprovalLevel, text: &str, denied: &[Item]) -> Verdict {
    level.decide(&Act::parse(text).unwrap(), denied, &RiskSizes::shipped())
}

#[test]
fn never_ask_answers_every_locked_act_with_allow() {
    let never = ApprovalLevel::preset(Preset::NeverAsk);
    assert!(never.never_asks());
    for text in [
        "plugin.grant:docker:program:bash",
        "workspace.delete:diet-plan",
        "tool.add:papote.send_message",
        "network:https://crates.io",
        "settings.change:approvalLevels",
    ] {
        let v = decide(&never, text, &[]);
        assert_eq!(
            (v.state, v.matched),
            (State::Allow, Matched::EverythingElse),
            "{text}"
        );
    }
    assert!(never.never_used(&[], &RiskSizes::shipped()).is_empty());
}

#[test]
fn only_most_important_still_asks_where_never_ask_used_to() {
    let important = ApprovalLevel::preset(Preset::OnlyMostImportant);
    assert!(!important.never_asks());
    for (text, matched) in [
        ("plugin.grant:docker:program:bash", Matched::Locked(0)),
        ("workspace.delete:diet-plan", Matched::Locked(1)),
        ("tool.add:papote.send_message", Matched::Locked(2)),
        ("network:https://crates.io", Matched::Rule(0)),
    ] {
        let v = decide(&important, text, &[]);
        assert_eq!((v.state, v.matched), (State::Ask, matched), "{text}");
    }
}

#[test]
fn a_deny_still_refuses_on_a_level_that_never_asks() {
    let mut never = ApprovalLevel::preset(Preset::NeverAsk);
    let denied = [Item::parse("workspace.delete:*").unwrap()];
    let v = decide(&never, "workspace.delete:site", &denied);
    assert_eq!((v.state, v.matched), (State::Deny, Matched::AlwaysDeny(0)));
    // A Deny row of its own keeps it a level that never asks.
    never.rules.push(Rule {
        item: Item::parse("plugin.grant:*").unwrap(),
        size: SizeCondition::Large,
        state: State::Deny,
        once_a_turn: false,
    });
    assert!(never.never_asks());
    let v = decide(&never, "plugin.grant:docker:program:bash", &[]);
    assert_eq!((v.state, v.matched), (State::Deny, Matched::Rule(0)));
}

#[test]
fn one_ask_row_brings_the_locked_rows_back() {
    let mut edited = ApprovalLevel::preset(Preset::NeverAsk);
    edited.rules.push(Rule {
        item: Item::parse("program:bash").unwrap(),
        size: SizeCondition::Any,
        state: State::Ask,
        once_a_turn: false,
    });
    assert!(!edited.never_asks());
    let v = decide(&edited, "workspace.delete:site", &[]);
    assert_eq!((v.state, v.matched), (State::Ask, Matched::Locked(1)));
    // An Everything else that asks too.
    let asks_all = ApprovalLevel {
        everything_else: State::Ask,
        ..ApprovalLevel::preset(Preset::NeverAsk)
    };
    assert!(!asks_all.never_asks());
    // The other presets all ask somewhere.
    for p in [
        Preset::AskEvery,
        Preset::AskForShells,
        Preset::OnlyMostImportant,
    ] {
        assert!(!ApprovalLevel::preset(p).never_asks(), "{p:?}");
    }
}
