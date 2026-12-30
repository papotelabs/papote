//! A move between Papote's levels, read on the probes: what stops asking, what starts, what
//! asks at every level, and how the card lays it out.

use super::*;
use crate::permission_items::{Preset, locked_rules};

fn moved(from: Preset, to: Preset) -> LevelMove {
    LevelMove::of(
        &ApprovalLevel::preset(from),
        &ApprovalLevel::preset(to),
        &RiskSizes::shipped(),
    )
}

/// What every level that asks at all asks, whatever its rules say.
const ASKING_WORDS: [&str; 6] = [
    "giving a plugin a large permission",
    "deleting a workspace",
    "adding a large tool to a conversation",
    "adding or proposing a plugin",
    "sending a message into another conversation",
    "changing the security settings (level rules, risk sizes, Papote's permissions, secrets)",
];

#[test]
fn every_probe_is_an_act() {
    let texts = PROBES.iter().map(|p| p.0).chain(ASKING.iter().map(|a| a.0));
    for text in texts {
        assert!(crate::permission_items::Act::parse(text).is_ok(), "{text}");
    }
    // The first three are the locked rows, in their order.
    for (rule, (text, size, _)) in locked_rules().iter().zip(ASKING) {
        let item = Item::parse(text).unwrap();
        assert!(rule.item.covers(&item) && rule.size.admits(size), "{text}");
    }
}

#[test]
fn only_most_important_to_never_ask_stops_asking_whatever_still_asked() {
    let m = moved(Preset::OnlyMostImportant, Preset::NeverAsk);
    assert_eq!(m.before.id, "important-only");
    assert_eq!(m.after.name, "Never ask");
    assert!(m.widens);
    let mut stops = vec!["a command reaching a host no rule names"];
    stops.extend(ASKING_WORDS);
    assert_eq!(m.stops_asking, stops);
    assert!(m.starts_asking.is_empty() && m.now_refused.is_empty());
    assert!(m.level_asks.is_empty(), "Never ask asks nothing of its own");
    assert_eq!(
        m.still_asks(),
        [
            "installing a plugin from a Marketplace source",
            "linking an MCP server",
            "a plugin's own confirmation",
        ]
    );
}

#[test]
fn ask_for_shells_to_only_most_important_stops_asking_before_shells_tools_and_agents() {
    let m = moved(Preset::AskForShells, Preset::OnlyMostImportant);
    assert!(m.widens);
    assert_eq!(
        m.stops_asking[0],
        "shells and interpreters (bash, python, node…)"
    );
    assert!(m.stops_asking.contains(&"calling another agent".to_owned()));
    assert!(
        !m.stops_asking
            .contains(&"other programs (ffmpeg, rg…)".to_owned())
    );
    assert_eq!(m.level_asks, ["a command reaching a host no rule names"]);
    let still = m.still_asks();
    for asked in ASKING_WORDS {
        assert!(still.contains(&asked.to_owned()), "{asked}: {still:?}");
    }
}

#[test]
fn a_stricter_level_starts_asking_and_does_not_widen() {
    let m = moved(Preset::NeverAsk, Preset::AskEvery);
    assert!(!m.widens);
    assert!(m.stops_asking.is_empty());
    assert_eq!(m.starts_asking.len(), PROBES.len() + ASKING.len());
    assert_eq!(m.level_asks.len(), PROBES.len());

    let same = moved(Preset::NeverAsk, Preset::NeverAsk);
    assert!(same.same_level() && !same.widens);
    assert!(same.stops_asking.is_empty() && same.starts_asking.is_empty());
}

#[test]
fn a_level_that_refuses_widens_when_it_only_asks_after() {
    let mut deny = ApprovalLevel::preset(Preset::AskEvery);
    deny.id = "deny".into();
    deny.everything_else = State::Deny;
    let ask = ApprovalLevel::preset(Preset::AskEvery);
    let m = LevelMove::of(&deny, &ask, &RiskSizes::shipped());
    assert!(m.widens, "refused → asked lets more through");
    // A level that refuses all has no Ask row, so no locked row: it refuses those too.
    let back = LevelMove::of(&ask, &deny, &RiskSizes::shipped());
    assert!(!back.widens);
    assert_eq!(back.now_refused.len(), PROBES.len() + ASKING.len());
    assert!(back.stops_asking.is_empty());
}

#[test]
fn the_card_puts_each_list_under_its_heading_and_leaves_out_empty_ones() {
    let card = moved(Preset::AskForShells, Preset::OnlyMostImportant).card_sections();
    assert!(
        card.contains(
            "**Stops asking: runs without a card**\n\n- shells and interpreters (bash, python, \
             node…)\n"
        ),
        "{card}"
    );
    assert!(
        card.contains("**Still asks, at every level**\n\n- giving a plugin a large permission\n")
    );
    assert!(!card.contains("Starts asking"));
    assert!(card.contains("**Still asks on Only most important**"));

    let card = moved(Preset::OnlyMostImportant, Preset::NeverAsk).card_sections();
    assert!(!card.contains("Still asks on Never ask"), "{card}");
    assert!(
        card.contains("**Still asks, at every level**\n\n- installing a plugin"),
        "{card}"
    );

    let card = moved(Preset::NeverAsk, Preset::OnlyMostImportant).card_sections();
    assert!(card.contains("**Starts asking**"), "{card}");
    assert!(
        card.contains("**Still asks on Only most important**"),
        "{card}"
    );

    let answer = moved(Preset::OnlyMostImportant, Preset::NeverAsk).json();
    assert_eq!(answer["before"]["name"], "Only most important");
    assert_eq!(answer["after"]["id"], "never");
    assert!(
        answer["stillAsks"]
            .as_array()
            .is_some_and(|a| !a.is_empty())
    );
}

#[test]
fn a_level_given_the_locked_rows_as_its_own_shows_every_card_again() {
    use crate::permission_items::{Rule, SizeCondition};
    // *Never ask* as 0.1.17 left it with its `network:*` row set to Allow, then with the
    // locked rows put first as rules of its own (database step 40).
    let mut quiet = ApprovalLevel::preset(Preset::NeverAsk);
    quiet.rules.push(Rule {
        item: Item::parse("network:*").unwrap(),
        size: SizeCondition::Any,
        state: State::Allow,
        once_a_turn: false,
    });
    let mut upgraded = quiet.clone();
    upgraded.rules.splice(0..0, locked_rules());
    assert!(quiet.never_asks() && !upgraded.never_asks());
    for (i, (text, size, _)) in ASKING.iter().enumerate() {
        let item = Item::parse(text).unwrap();
        assert_eq!(asking_state(&quiet, i, &item, *size, &[]), State::Allow);
        assert_eq!(
            asking_state(&upgraded, i, &item, *size, &[]),
            State::Ask,
            "{text}"
        );
    }
    let m = LevelMove::of(&quiet, &upgraded, &RiskSizes::shipped());
    assert_eq!(m.starts_asking, ASKING_WORDS);
    assert!(!m.widens);
    for asked in ASKING_WORDS {
        assert!(m.still_asks().contains(&asked.to_owned()), "{asked}");
    }
}

/// Papote's *Ask every* with one more row on `program:cargo`.
fn with_cargo(state: State) -> ApprovalLevel {
    use crate::permission_items::{Rule, SizeCondition};
    let mut level = ApprovalLevel::preset(Preset::AskEvery);
    level.rules.insert(
        0,
        Rule {
            item: Item::parse("program:cargo").unwrap(),
            size: SizeCondition::Any,
            state,
            once_a_turn: false,
        },
    );
    level
}

#[test]
fn a_rule_the_probes_do_not_cover_still_makes_the_move_widen() {
    let sizes = RiskSizes::shipped();
    let (asks, allows) = (with_cargo(State::Ask), with_cargo(State::Allow));
    let m = LevelMove::of(&asks, &allows, &sizes);
    assert!(m.stops_asking.is_empty(), "no probe names program:cargo");
    assert!(m.widens, "program:cargo now runs without a card");
    // The other way is narrower, and the same level is no change.
    assert!(!LevelMove::of(&allows, &asks, &sizes).widens);
    assert!(!LevelMove::of(&asks, &asks, &sizes).widens);
    // A rule of the old level counts too: it stops being judged by it.
    let denies = with_cargo(State::Deny);
    assert!(LevelMove::of(&denies, &asks, &sizes).widens);
}
