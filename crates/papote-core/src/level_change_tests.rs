//! A move between Papote's levels, read on the probes: what stops asking, what starts, what
//! asks at every level, and how the card lays it out.

use super::*;
use crate::permission_items::Preset;

fn moved(from: Preset, to: Preset) -> LevelMove {
    LevelMove::of(
        &ApprovalLevel::preset(from),
        &ApprovalLevel::preset(to),
        &RiskSizes::shipped(),
    )
}

#[test]
fn every_probe_is_an_act() {
    for (text, _, _) in PROBES {
        assert!(crate::permission_items::Act::parse(text).is_ok(), "{text}");
    }
}

#[test]
fn only_most_important_to_never_ask_says_what_stops_asking_and_what_still_asks() {
    let m = moved(Preset::OnlyMostImportant, Preset::NeverAsk);
    assert_eq!(m.before.id, "important-only");
    assert_eq!(m.after.name, "Never ask");
    assert!(m.widens);
    assert_eq!(
        m.stops_asking,
        [
            "large tools",
            "medium tools",
            "calling another agent",
            "changing a setting",
            "changing an approval level (a conversation's, or an agent's default)",
            "adding a plugin",
            "giving a plugin a small or medium permission",
            "adding a small or medium tool to a conversation",
            "opening a web page",
        ]
    );
    assert!(m.starts_asking.is_empty() && m.now_refused.is_empty());
    assert!(m.level_asks.is_empty(), "Never ask asks nothing of its own");
    let still = m.still_asks();
    for locked in [
        "giving a plugin a large permission",
        "deleting a workspace",
        "adding a large tool to a conversation",
    ] {
        assert!(still.contains(&locked.to_owned()), "{locked}: {still:?}");
    }
    assert!(
        still
            .iter()
            .any(|s| s.starts_with("changing the security settings"))
    );
}

#[test]
fn ask_for_shells_to_never_ask_also_stops_asking_before_shells() {
    let m = moved(Preset::AskForShells, Preset::NeverAsk);
    assert_eq!(
        m.stops_asking[0],
        "shells and interpreters (bash, python, node…)"
    );
    assert!(
        !m.stops_asking
            .contains(&"other programs (cargo, git…)".to_owned())
    );
}

#[test]
fn a_stricter_level_starts_asking_and_does_not_widen() {
    let m = moved(Preset::NeverAsk, Preset::AskEvery);
    assert!(!m.widens);
    assert!(m.stops_asking.is_empty());
    assert_eq!(m.starts_asking.len(), PROBES.len());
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
    let back = LevelMove::of(&ask, &deny, &RiskSizes::shipped());
    assert!(!back.widens);
    assert_eq!(back.now_refused.len(), PROBES.len());
}

#[test]
fn the_card_puts_each_list_under_its_heading_and_leaves_out_empty_ones() {
    let card = moved(Preset::OnlyMostImportant, Preset::NeverAsk).card_sections();
    assert!(
        card.contains("**Stops asking: runs without a card**\n\n- large tools\n"),
        "{card}"
    );
    assert!(
        card.contains("**Still asks, at every level**\n\n- giving a plugin a large permission\n")
    );
    assert!(!card.contains("Starts asking"));
    assert!(!card.contains("Still asks on Never ask"));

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
