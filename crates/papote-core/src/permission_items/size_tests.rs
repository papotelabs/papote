//! The sizes no row of the Risk sizes table changes: changing a security setting is large.

use super::tests::{UNIX, it};
use super::*;

#[test]
fn changing_a_security_setting_is_large_whatever_the_rows_say() {
    let mut s = RiskSizes::shipped_for(UNIX);
    for setting in ALWAYS_LARGE_SETTINGS {
        let act = format!("settings.change:{setting}");
        assert_eq!(s.size_of(&it(&act)), Size::Large, "{act}");
        // A row of the person's, or of an agent's, cannot make it smaller.
        s.set(it(&act), Size::Small);
        assert_eq!(s.size_of(&it(&act)), Size::Large, "{act}");
    }
    let other = it("settings.change:maxCostPerTurn");
    assert_eq!(s.size_of(&other), Size::Medium);
    // So a level's rule on large acts answers it, at any table.
    let mut level = ApprovalLevel::preset(Preset::NeverAsk);
    level.rules = vec![Rule {
        item: it("settings.change:*"),
        size: SizeCondition::Large,
        state: State::Deny,
        once_a_turn: false,
    }];
    let act = Act::parse("settings.change:riskSizes").unwrap();
    assert_eq!(level.decide(&act, &[], &s).state, State::Deny);
    let other = Act::new(other).unwrap();
    assert_eq!(level.decide(&other, &[], &s).state, State::Allow);
}
