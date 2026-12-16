//! Tests of the permission items' sizes and approval levels: the Risk sizes table, a declared
//! size and the rows that override it, the rules, the locked rows and the presets.

use super::tests::{UNIX, it};
use super::*;

// ---- sizes ----

fn size(sizes: &RiskSizes, text: &str) -> Size {
    sizes.size_of(&it(text))
}

#[test]
fn shipped_rows_and_kind_defaults() {
    let s = RiskSizes::shipped_for(UNIX);
    assert_eq!(s.rows().len(), 24 + 3 + 3 + 2 + 14);
    // Listing the conversations reads titles and tags only; tagging one has no row.
    assert_eq!(size(&s, "tool:papote.list_conversations"), Size::Small);
    assert_eq!(size(&s, "tool.add:papote.list_conversations"), Size::Small);
    assert_eq!(size(&s, "tool:papote.tag"), Size::Small);
    for p in [
        "bash",
        "sh",
        "zsh",
        "cmd",
        "powershell",
        "pwsh",
        "node",
        "deno",
        "bun",
        "python",
        "python3",
        "ruby",
        "perl",
        "docker",
        "kubectl",
        "ssh",
        "sudo",
        "podman",
        "nerdctl",
        "helm",
        "php",
        "scp",
        "doas",
        "runas",
    ] {
        assert_eq!(size(&s, &format!("program:{p}")), Size::Large, "{p}");
    }
    assert_eq!(size(&s, "program:cargo"), Size::Medium);
    assert_eq!(size(&s, "files.read:${home}/x"), Size::Small);
    assert_eq!(size(&s, "files.cache:${cache}/x"), Size::Small);
    assert_eq!(
        size(&s, "files.write:${workspace}/.papote/runner"),
        Size::Medium
    );
    assert_eq!(size(&s, "files.write:${data}/x"), Size::Medium);
    assert_eq!(size(&s, "files.write:${home}/x"), Size::Large);
    assert_eq!(size(&s, "files.write:/etc"), Size::Large);
    assert_eq!(size(&s, "network:https://crates.io"), Size::Small);
    assert_eq!(size(&s, "page:https://github.com"), Size::Small);
    assert_eq!(size(&s, "embed:http://localhost:5173"), Size::Small);
    assert_eq!(size(&s, "secret:git/token"), Size::Medium);
    assert_eq!(size(&s, "capability:clipboard.write"), Size::Small);
    assert_eq!(size(&s, "capability:capture.window"), Size::Small);
    assert_eq!(size(&s, "capability:terminal"), Size::Large);
    assert_eq!(size(&s, "tool:git.push"), Size::Small);
    assert_eq!(size(&s, "agent.call:nested:x"), Size::Medium);
    assert_eq!(size(&s, "settings.change:x"), Size::Medium);
    assert_eq!(size(&s, "plugin.add:docker"), Size::Medium);
    assert_eq!(size(&s, "workspace.delete:x"), Size::Large);
}

#[test]
fn a_glob_takes_the_largest_row_it_covers_and_at_least_its_kind() {
    let s = RiskSizes::shipped_for(UNIX);
    assert_eq!(size(&s, "program:*"), Size::Large);
    assert_eq!(size(&s, "program:py*"), Size::Large);
    assert_eq!(size(&s, "program:c*"), Size::Large); // covers `cmd`
    assert_eq!(size(&s, "program:cargo*"), Size::Medium);
    assert_eq!(size(&s, "network:*"), Size::Large);
    assert_eq!(size(&s, "network:https://*.github.com"), Size::Large);
    assert_eq!(size(&s, "page:*"), Size::Large);
    assert_eq!(size(&s, "files.write:${workspace}/**"), Size::Medium);
    assert_eq!(size(&s, "files.write:${workspace}/src/**"), Size::Medium);
    assert_eq!(size(&s, "files.write:${home}/**"), Size::Large);
    assert_eq!(size(&s, "files.read:${home}/**"), Size::Small);
    // Papote sizes some of its own tools large (setting changes, plugins, links, workspaces).
    assert_eq!(size(&s, "tool:*"), Size::Large);
    assert_eq!(size(&s, "tool:git.*"), Size::Small);
}

#[test]
fn a_tool_row_and_edits_change_sizes() {
    let mut s = RiskSizes::shipped_for(UNIX);
    s.set(it("tool:git.push"), Size::Large);
    s.set(it("tool:git.commit"), Size::Medium);
    assert_eq!(size(&s, "tool:git.push"), Size::Large);
    assert_eq!(size(&s, "tool:git.status"), Size::Small);
    assert_eq!(size(&s, "tool:git.*"), Size::Large);
    assert_eq!(size(&s, "tool:*"), Size::Large);
    s.set(it("program:bash"), Size::Small);
    assert_eq!(size(&s, "program:bash"), Size::Small);
    assert!(s.remove(&it("program:bash")));
    assert!(!s.remove(&it("program:bash")));
    assert_eq!(size(&s, "program:bash"), Size::Medium);
    s.set(it("files.write:${workspace}/.git/**"), Size::Large);
    assert_eq!(
        size(&s, "files.write:${workspace}/.git/config"),
        Size::Large
    );
    assert_eq!(size(&s, "files.write:${workspace}/src/a"), Size::Medium);
}

#[test]
fn a_grant_takes_the_size_of_what_it_wraps() {
    let s = RiskSizes::shipped_for(UNIX);
    assert_eq!(
        size(&s, "plugin.grant:docker:network:https://ghcr.io"),
        Size::Small
    );
    assert_eq!(size(&s, "plugin.grant:docker:program:bash"), Size::Large);
    assert_eq!(size(&s, "plugin.grant:docker:network:*"), Size::Large);
    assert_eq!(size(&s, "plugin.grant:papote:program:cargo"), Size::Medium);
    assert_eq!(size(&s, "plugin.grant:docker:*"), Size::Large);
    assert_eq!(size(&s, "plugin.grant:*"), Size::Large);
}

#[test]
fn sizes_serialise_as_a_list_of_rows() {
    let mut s = RiskSizes::empty();
    s.set(it("program:bash"), Size::Large);
    let json = serde_json::to_value(&s).unwrap();
    assert_eq!(
        json,
        serde_json::json!([{"item": "program:bash", "size": "large"}])
    );
    assert_eq!(serde_json::from_value::<RiskSizes>(json).unwrap(), s);
}

#[test]
fn a_row_of_the_table_overrides_the_size_a_manifest_declares() {
    let mut s = RiskSizes::shipped_for(UNIX);
    s.set(it("tool:git.push"), Size::Large);
    s.set(it("tool:git.status"), Size::Small);
    let declared = |s: &RiskSizes, text: &str, size| s.size_of_declared(&it(text), size);
    assert_eq!(
        declared(&s, "tool:git.push", Size::Small),
        Size::Large,
        "understated"
    );
    assert_eq!(
        declared(&s, "tool:git.status", Size::Large),
        Size::Small,
        "lowered"
    );
    assert_eq!(
        declared(&s, "tool:git.commit", Size::Medium),
        Size::Medium,
        "no row"
    );
    s.set(it("tool:git.*"), Size::Large);
    assert_eq!(declared(&s, "tool:git.commit", Size::Small), Size::Large);
    s.set(it("tool:*"), Size::Large);
    assert_eq!(
        declared(&s, "tool:docker.ps", Size::Small),
        Size::Small,
        "a bare `*` row sizes only globs"
    );

    // `tool:*` · medium or large → Ask fires on the person's size, not the manifest's.
    let important = ApprovalLevel::preset(Preset::OnlyMostImportant);
    let push = Act::parse_for("tool:git.push", UNIX).unwrap();
    let ps = Act::parse_for("tool:docker.ps", UNIX).unwrap();
    assert_eq!(
        important.decide_declared(&push, &[], &s, Size::Small).state,
        State::Ask
    );
    assert_eq!(
        important.decide_declared(&ps, &[], &s, Size::Small).state,
        State::Allow
    );
    assert_eq!(
        important.decide_declared(&ps, &[], &s, Size::Large).state,
        State::Ask
    );
}

// ---- levels ----

fn verdict(level: &ApprovalLevel, text: &str) -> Verdict {
    let mut sizes = RiskSizes::shipped();
    sizes.set(Item::parse("tool:git.push").unwrap(), Size::Large);
    sizes.set(Item::parse("tool:git.commit").unwrap(), Size::Medium);
    level.decide(&Act::parse(text).unwrap(), &[], &sizes)
}

fn state(level: &ApprovalLevel, text: &str) -> State {
    verdict(level, text).state
}

fn rule(item: &str, size: SizeCondition, state: State) -> Rule {
    Rule {
        item: Item::parse(item).unwrap(),
        size,
        state,
        once_a_turn: false,
    }
}

fn level(rules: Vec<Rule>, everything_else: State) -> ApprovalLevel {
    ApprovalLevel {
        id: "mine".into(),
        name: "Mine".into(),
        description: String::new(),
        rules,
        everything_else,
    }
}

#[test]
fn the_first_matching_rule_answers() {
    use SizeCondition::{Any, Large};
    let ok = level(
        vec![
            rule("program:cargo", Any, State::Allow),
            rule("program:*", Large, State::Ask),
        ],
        State::Deny,
    );
    assert_eq!(state(&ok, "program:cargo"), State::Allow);
    assert_eq!(state(&ok, "program:bash"), State::Ask);
    assert_eq!(state(&ok, "program:git"), State::Deny);
    assert_eq!(verdict(&ok, "program:bash").matched, Matched::Rule(1));
    assert_eq!(verdict(&ok, "program:git").matched, Matched::EverythingElse);
    let swapped = level(
        vec![
            rule("program:*", Any, State::Ask),
            rule("program:cargo", Any, State::Allow),
        ],
        State::Allow,
    );
    assert_eq!(state(&swapped, "program:cargo"), State::Ask);
}

#[test]
fn size_conditions_narrow_a_rule() {
    use SizeCondition::{Large, MediumOrLarge};
    let l = level(
        vec![
            rule("tool:*", MediumOrLarge, State::Ask),
            rule("program:*", Large, State::Deny),
        ],
        State::Allow,
    );
    assert_eq!(state(&l, "tool:git.status"), State::Allow);
    assert_eq!(state(&l, "tool:git.commit"), State::Ask);
    assert_eq!(state(&l, "tool:git.push"), State::Ask);
    assert_eq!(state(&l, "program:cargo"), State::Allow);
    assert_eq!(state(&l, "program:bash"), State::Deny);
    assert!(SizeCondition::Any.admits(Size::Small));
    assert!(!SizeCondition::MediumOrLarge.admits(Size::Small));
    assert!(!SizeCondition::Large.admits(Size::Medium));
}

#[test]
fn the_locked_rows_cannot_be_made_allow() {
    use SizeCondition::Any;
    let l = level(
        vec![
            rule("plugin.grant:*", Any, State::Allow),
            rule("workspace.delete:*", Any, State::Allow),
        ],
        State::Allow,
    );
    assert_eq!(state(&l, "plugin.grant:docker:program:bash"), State::Ask);
    assert_eq!(
        verdict(&l, "plugin.grant:docker:program:bash").matched,
        Matched::Locked(0)
    );
    assert_eq!(
        state(&l, "plugin.grant:docker:network:https://ghcr.io"),
        State::Allow
    );
    assert_eq!(state(&l, "workspace.delete:diet-plan"), State::Ask);
    assert_eq!(
        verdict(&l, "workspace.delete:diet-plan").matched,
        Matched::Locked(1)
    );
    let deny_all = level(vec![], State::Deny);
    assert_eq!(state(&deny_all, "workspace.delete:x"), State::Ask);
    let locked = locked_rules();
    assert_eq!(locked.len(), 3);
    assert_eq!(locked[2].item, Item::parse("tool.add:*").unwrap());
    assert_eq!(locked[2].size, SizeCondition::Large);
    // Built without parsing, they are the items the page writes.
    assert_eq!(locked[0].item, Item::parse("plugin.grant:*").unwrap());
    assert_eq!(locked[1].item, Item::parse("workspace.delete:*").unwrap());
    assert_eq!(locked[0].item.to_string(), "plugin.grant:*");
}

#[test]
fn only_never_ask_and_its_likes_ask_nothing() {
    let sizes = RiskSizes::shipped();
    assert!(ApprovalLevel::preset(Preset::NeverAsk).asks_nothing(&sizes));
    for p in [
        Preset::AskEvery,
        Preset::AskForShells,
        Preset::OnlyMostImportant,
    ] {
        assert!(!ApprovalLevel::preset(p).asks_nothing(&sizes), "{p:?}");
    }
    // Each probe counts: asking only before a shell is enough to ask something.
    let shells = level(
        vec![rule("program:bash", SizeCondition::Any, State::Ask)],
        State::Allow,
    );
    assert!(!shells.asks_nothing(&sizes));
    let pages = level(
        vec![rule("page:*", SizeCondition::Any, State::Deny)],
        State::Allow,
    );
    assert!(!pages.asks_nothing(&sizes));
}

#[test]
fn never_used_finds_rules_a_rule_above_covers() {
    use SizeCondition::{Any, Large, MediumOrLarge};
    let mut sizes = RiskSizes::shipped();
    sizes.set(Item::parse("tool:git.push").unwrap(), Size::Large);
    let l = level(
        vec![
            rule("program:*", Any, State::Ask),
            rule("program:cargo", Any, State::Allow),
            rule("tool:*", MediumOrLarge, State::Ask),
            rule("tool:git.*", Large, State::Allow),
            rule("tool:git.push", MediumOrLarge, State::Allow),
            rule("tool:*", Any, State::Allow),
            rule("workspace.delete:x", Any, State::Deny),
            rule("plugin.grant:docker:*", Large, State::Allow),
            rule("plugin.grant:docker:*", Any, State::Allow),
        ],
        State::Allow,
    );
    let found: Vec<(usize, Matched)> = l
        .never_used(&[], &sizes)
        .into_iter()
        .map(|n| (n.rule, n.covered_by))
        .collect();
    assert_eq!(
        found,
        vec![
            (1, Matched::Rule(0)),
            (3, Matched::Rule(2)),
            (4, Matched::Rule(2)),
            (6, Matched::Locked(1)),
            (7, Matched::Locked(0)),
        ]
    );
}

#[test]
fn a_rule_on_a_value_below_a_sized_rule_is_reached_by_its_own_size() {
    use SizeCondition::{Any, Large};
    let sizes = RiskSizes::shipped();
    // cargo is medium: `program:*` · large never answers for it, so its own rule is used.
    let l = level(
        vec![
            rule("program:*", Large, State::Ask),
            rule("program:cargo", Any, State::Allow),
        ],
        State::Deny,
    );
    assert!(l.never_used(&[], &sizes).is_empty());
    // bash is large: the rule above answers first.
    let l = level(
        vec![
            rule("program:*", Large, State::Ask),
            rule("program:bash", Any, State::Allow),
        ],
        State::Deny,
    );
    assert_eq!(l.never_used(&[], &sizes).len(), 1);
}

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
    assert_eq!(ask(&shells, "program:cargo"), State::Allow);
    assert_eq!(ask(&shells, "page:https://github.com"), State::Allow);
    assert_eq!(ask(&shells, "tool:git.push"), State::Ask);
    assert_eq!(ask(&shells, "tool:git.status"), State::Allow);
    assert_eq!(ask(&shells, "plugin.add:docker"), State::Ask);

    let important = ApprovalLevel::preset(Preset::OnlyMostImportant);
    let items: Vec<String> = important.rules.iter().map(|r| r.item.to_string()).collect();
    assert_eq!(
        items,
        [
            "tool:*",
            "agent.call:*",
            "settings.change:*",
            "plugin.add:*",
            "tool.add:*",
            "plugin.grant:*",
            "page:*",
            "network:*"
        ]
    );
    assert_eq!(ask(&important, "program:bash"), State::Allow);
    assert_eq!(ask(&important, "page:https://github.com"), State::Ask);
    assert_eq!(ask(&important, "tool:git.commit"), State::Ask);
    assert_eq!(ask(&important, "agent.call:nested:x"), State::Ask);
    assert_eq!(
        ask(&important, "settings.change:maxCostPerTurn"),
        State::Ask
    );
    assert_eq!(
        ask(&important, "plugin.grant:docker:network:https://ghcr.io"),
        State::Ask
    );
    assert_eq!(ask(&important, "files.write:${home}/x"), State::Allow);
    assert_eq!(Preset::default(), Preset::OnlyMostImportant);

    let never = ApprovalLevel::preset(Preset::NeverAsk);
    let items: Vec<String> = never.rules.iter().map(|r| r.item.to_string()).collect();
    assert_eq!(items, ["network:*"]);
    assert_eq!(ask(&never, "network:https://crates.io"), State::Ask);
    assert_eq!(ask(&never, "tool:git.push"), State::Allow);
    assert_eq!(
        ask(&never, "plugin.grant:docker:network:https://ghcr.io"),
        State::Allow
    );
    // The locked row: a large grant still asks.
    assert_eq!(ask(&never, "plugin.grant:docker:program:bash"), State::Ask);
    assert_eq!(ask(&never, "workspace.delete:x"), State::Ask);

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

#[test]
fn once_a_turn_is_only_reported_on_ask() {
    let mut l = level(
        vec![rule("program:*", SizeCondition::Any, State::Allow)],
        State::Allow,
    );
    l.rules[0].once_a_turn = true;
    assert!(!verdict(&l, "program:bash").once_a_turn);
}

#[test]
fn a_level_round_trips_in_the_pages_shape() {
    let l = ApprovalLevel::preset(Preset::AskForShells);
    let json = serde_json::to_value(&l).unwrap();
    assert_eq!(json["id"], "ask-large");
    assert_eq!(json["rules"][0]["item"], "program:*");
    assert_eq!(json["rules"][0]["size"], "large");
    assert_eq!(json["rules"][0]["state"], "ask");
    assert_eq!(json["rules"][0]["onceATurn"], true);
    assert_eq!(json["rules"][1]["size"], "medium-or-large");
    assert!(json["rules"][2].get("size").is_none());
    assert!(json["rules"][2].get("onceATurn").is_none());
    assert_eq!(json["everythingElse"], "allow");
    assert_eq!(serde_json::from_value::<ApprovalLevel>(json).unwrap(), l);
    let bad = r#"{"id":"x","name":"x","description":"","rules":[{"item":"program:*","state":"maybe"}],"everythingElse":"allow"}"#;
    assert!(serde_json::from_str::<ApprovalLevel>(bad).is_err());
}
