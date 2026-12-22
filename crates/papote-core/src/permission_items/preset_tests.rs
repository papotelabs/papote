//! Tests of the four approval-level presets.

use super::level_tests::{state, verdict};
use super::*;

#[test]
fn the_four_presets_are_the_pages_table() {
    let ask = |l: &ApprovalLevel, t: &str| state(l, t);
    let every = ApprovalLevel::preset(Preset::AskEvery);
    assert!(every.rules.is_empty());
    assert_eq!(every.everything_else, State::Ask);
    assert_eq!(ask(&every, "program:cargo"), State::Ask);

    let shells = ApprovalLevel::preset(Preset::AskForShells);
    let items: Vec<String> = shells.rules.iter().map(|r| r.item.to_string()).collect();
    assert_eq!(
        items,
        [
            "program:*",
            "tool:*",
            "agent.call:*",
            "settings.change:*",
            "plugin.add:*",
            "tool.add:*",
            "plugin.grant:*",
            "network:*"
        ]
    );
    assert_eq!(shells.rules[0].size, SizeCondition::Large);
    assert!(shells.rules[0].once_a_turn);
    assert_eq!(shells.rules[1].size, SizeCondition::MediumOrLarge);
    assert!(shells.rules.iter().skip(1).all(|r| !r.once_a_turn));
    assert!(shells.rules.iter().all(|r| r.state == State::Ask));
    assert_eq!(shells.everything_else, State::Allow);
    let v = verdict(&shells, "program:bash");
    assert_eq!((v.state, v.once_a_turn), (State::Ask, true));
    assert_eq!(ask(&shells, "program:ffmpeg"), State::Allow);
    for p in ["program:cargo", "program:git.exe"] {
        let v = verdict(&shells, p);
        assert_eq!((v.state, v.once_a_turn), (State::Ask, true), "{p}");
    }
    assert_eq!(ask(&shells, "page:https://github.com"), State::Allow);
    assert_eq!(ask(&shells, "tool:git.push"), State::Ask);
    assert_eq!(ask(&shells, "tool:git.status"), State::Allow);
    assert_eq!(ask(&shells, "plugin.add:docker"), State::Ask);

    // Only most important asks before a host no rule names, and on the locked rows.
    let important = ApprovalLevel::preset(Preset::OnlyMostImportant);
    let items: Vec<String> = important.rules.iter().map(|r| r.item.to_string()).collect();
    assert_eq!(items, ["network:*"]);
    assert_eq!(ask(&important, "network:https://crates.io"), State::Ask);
    assert_eq!(ask(&important, "tool:git.push"), State::Allow);
    assert_eq!(ask(&important, "page:https://github.com"), State::Allow);
    assert_eq!(
        ask(&important, "plugin.grant:docker:network:https://ghcr.io"),
        State::Allow
    );
    assert_eq!(
        ask(&important, "plugin.grant:docker:program:bash"),
        State::Ask
    );
    assert_eq!(ask(&important, "workspace.delete:x"), State::Ask);
    assert_eq!(Preset::default(), Preset::OnlyMostImportant);

    // Never ask has no row that asks: not even a locked one.
    let never = ApprovalLevel::preset(Preset::NeverAsk);
    assert!(never.rules.is_empty());
    assert_eq!(never.everything_else, State::Allow);
    assert_eq!(ask(&never, "network:https://crates.io"), State::Allow);
    assert_eq!(
        ask(&never, "plugin.grant:docker:program:bash"),
        State::Allow
    );
    assert_eq!(ask(&never, "workspace.delete:x"), State::Allow);

    for p in Preset::ALL {
        let level = ApprovalLevel::preset(p);
        assert_eq!(level.id, p.id());
        assert_eq!(Preset::from_id(p.id()), Some(p));
        assert!(
            level.never_used(&[], &RiskSizes::shipped()).is_empty(),
            "{}",
            p.name()
        );
    }
    assert_eq!(Preset::from_id("nope"), None);
}
