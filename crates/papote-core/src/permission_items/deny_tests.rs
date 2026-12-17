//! Tests of a workspace's Always deny list as a level answers from it: after the locked rows,
//! before every rule, and in the editor's "Never used" warning.

use super::*;

fn allow(text: &str) -> Rule {
    Rule {
        item: Item::parse(text).unwrap(),
        size: SizeCondition::Any,
        state: State::Allow,
        once_a_turn: false,
    }
}

#[test]
fn always_deny_answers_after_the_locked_rows_and_before_every_rule() {
    let sizes = RiskSizes::shipped();
    let denied = [
        Item::parse("program:docker").unwrap(),
        Item::parse("network:https://*.example.com").unwrap(),
        Item::parse("workspace.delete:*").unwrap(),
    ];
    let l = ApprovalLevel {
        id: "mine".into(),
        name: "Mine".into(),
        description: String::new(),
        rules: vec![allow("program:docker"), allow("program:git")],
        everything_else: State::Allow,
    };
    let decide = |text: &str| l.decide(&Act::parse(text).unwrap(), &denied, &sizes);
    let docker = decide("program:docker");
    assert_eq!(
        (docker.state, docker.matched),
        (State::Deny, Matched::AlwaysDeny(0)),
        "above the level's own allow row"
    );
    let host = decide("network:https://api.example.com");
    assert_eq!(host.matched, Matched::AlwaysDeny(1));
    assert_eq!(decide("program:git").matched, Matched::Rule(1));
    // A locked row answers first: Always deny cannot turn an Ask of it into a Deny.
    let delete = decide("workspace.delete:site");
    assert_eq!(
        (delete.state, delete.matched),
        (State::Ask, Matched::Locked(1))
    );
    // Without the list, the level alone answers.
    let alone = l.decide(&Act::parse("program:docker").unwrap(), &[], &sizes);
    assert_eq!(alone.state, State::Allow);
    // A rule an Always deny item covers is never used.
    let found: Vec<(usize, Matched)> = l
        .never_used(&denied, &sizes)
        .into_iter()
        .map(|n| (n.rule, n.covered_by))
        .collect();
    assert_eq!(found, [(0, Matched::AlwaysDeny(0))]);
    assert_eq!(
        serde_json::to_value(Matched::AlwaysDeny(2)).unwrap(),
        serde_json::json!({ "row": "always-deny", "index": 2 })
    );
    // "Never ask" is the level's own answer: a list that only refuses does not change it.
    assert!(ApprovalLevel::preset(Preset::NeverAsk).asks_nothing(&sizes));
}
