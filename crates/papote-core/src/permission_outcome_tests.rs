//! What a request would come to, per level and size, and the words results say it with.

use super::*;
use crate::permission_items::{Preset, Rule, SizeCondition};
use crate::plugin::names::GrantOwner;
use crate::plugin::refused::RefusedResource;

fn item(text: &str) -> Item {
    Item::parse(text).unwrap_or_else(|e| panic!("{text}: {e}"))
}

/// A level of the person's own: Papote's *Only most important* with a `plugin.grant:*` row set
/// to `state` first, so it adds or refuses a small or medium permission by itself and, asking
/// before a host, keeps the locked rows.
fn custom(state: State) -> ApprovalLevel {
    let mut level = ApprovalLevel::preset(Preset::OnlyMostImportant);
    level.id = "custom".into();
    level.rules.insert(
        0,
        Rule {
            item: item("plugin.grant:*"),
            size: SizeCondition::Any,
            state,
            once_a_turn: false,
        },
    );
    level
}

fn at(level: &ApprovalLevel, text: &str, granted: &[&str], blocked: &[&str]) -> Outcome {
    let granted: Vec<Item> = granted.iter().map(|t| item(t)).collect();
    let blocked: Vec<Item> = blocked.iter().map(|t| item(t)).collect();
    outcome(
        "demo",
        &item(text),
        &granted,
        &blocked,
        (level, &[]),
        &RiskSizes::shipped(),
    )
    .unwrap()
}

const SMALL: &str = "embed:http://localhost:8766";
const MEDIUM: &str = "secret:git/token";
const LARGE: &str = "program:bash";

/// What the permissions text tells every agent of the shipped levels: Ask every and Ask for
/// shells ask on a card before adding an item of any size; Only most important adds a small or
/// medium one at once and asks for a large one (the locked row); Never ask adds every one at
/// once. None refuses one.
#[test]
fn the_shipped_levels_ask_on_a_card_but_the_two_most_permissive_add_at_once() {
    for preset in Preset::ALL {
        let level = ApprovalLevel::preset(preset);
        for text in [SMALL, MEDIUM, LARGE] {
            let expected = match preset {
                Preset::NeverAsk => Outcome::AtOnce,
                Preset::OnlyMostImportant if text != LARGE => Outcome::AtOnce,
                _ => Outcome::Card,
            };
            assert_eq!(at(&level, text, &[], &[]), expected, "{preset:?} {text}");
        }
    }
}

#[test]
fn a_level_of_the_persons_adds_or_refuses_small_and_medium_and_large_always_asks() {
    let allows = custom(State::Allow);
    assert_eq!(at(&allows, SMALL, &[], &[]), Outcome::AtOnce);
    assert_eq!(at(&allows, MEDIUM, &[], &[]), Outcome::AtOnce);
    // The locked row: no rule lets a large item through, or refuses it, without the person.
    assert_eq!(at(&allows, LARGE, &[], &[]), Outcome::Card);
    assert_eq!(
        at(&allows, "embed:http://localhost:*", &[], &[]),
        Outcome::Card
    );
    let denies = custom(State::Deny);
    assert_eq!(at(&denies, SMALL, &[], &[]), Outcome::Refused);
    assert_eq!(at(&denies, MEDIUM, &[], &[]), Outcome::Refused);
    assert_eq!(at(&denies, LARGE, &[], &[]), Outcome::Card);
}

#[test]
fn the_lists_answer_before_the_level() {
    let allows = custom(State::Allow);
    assert_eq!(at(&allows, SMALL, &[SMALL], &[]), Outcome::Granted);
    assert_eq!(at(&allows, SMALL, &[], &[SMALL]), Outcome::Blocked);
    assert_eq!(at(&allows, SMALL, &[], &["embed:*"]), Outcome::Blocked);
    // A value beats a blocked glob.
    assert_eq!(at(&allows, SMALL, &[SMALL], &["embed:*"]), Outcome::Granted);
    let denies = custom(State::Deny);
    assert_eq!(at(&denies, SMALL, &[SMALL], &[]), Outcome::Granted);
}

#[test]
fn a_request_that_cannot_be_made_is_an_error() {
    let level = custom(State::Allow);
    let sizes = RiskSizes::shipped();
    let wrapped = item("plugin.grant:demo:program:git");
    let judged = (&level, &[][..]);
    assert!(outcome("demo", &wrapped, &[], &[], judged, &sizes).is_err());
    assert!(outcome("Not An Id", &item(SMALL), &[], &[], judged, &sizes).is_err());
}

#[test]
fn each_outcome_names_the_tool_or_who_alone_can_act() {
    let said = |o: Outcome| o.next_step("demo");
    assert_eq!(
        said(Outcome::AtOnce),
        "papote__request_permission adds it at once at your approval level"
    );
    assert_eq!(
        said(Outcome::Card),
        "papote__request_permission asks the person on a card"
    );
    assert_eq!(
        said(Outcome::Refused),
        "your approval level refuses to add it; only the person can, in the plugin's settings"
    );
    assert_eq!(
        said(Outcome::Blocked),
        "blocked by the person; only they can unblock it, in the plugin's settings"
    );
    // Papote has no lists of its own: the workspace's approval levels answer for it.
    assert!(
        Outcome::Blocked
            .next_step("papote")
            .ends_with("in Settings › Agents & models › Approval levels")
    );
    // Only the two outcomes the agent cannot act on send it to the person's settings.
    for o in [Outcome::AtOnce, Outcome::Card, Outcome::Granted] {
        assert!(!said(o).to_lowercase().contains("settings"), "{o:?}");
    }
}

#[test]
fn the_gaps_are_what_the_manifest_asks_that_the_lists_do_not_grant() {
    let requested = [
        item(SMALL),
        item(MEDIUM),
        item(LARGE),
        item("network:https://x.example"),
    ];
    let found = gaps(
        "demo",
        &requested,
        &[item(MEDIUM)],
        &[item("network:https://x.example")],
        (&custom(State::Allow), &[]),
        &RiskSizes::shipped(),
    );
    let seen: Vec<(String, Size, Outcome)> = found
        .iter()
        .map(|g| (g.item.to_string(), g.size, g.outcome))
        .collect();
    assert_eq!(
        seen,
        [
            (SMALL.to_owned(), Size::Small, Outcome::AtOnce),
            (LARGE.to_owned(), Size::Large, Outcome::Card),
            (
                "network:https://x.example".to_owned(),
                Size::Small,
                Outcome::Blocked
            ),
        ]
    );
    let text = gaps_text("demo", &found).unwrap();
    assert_eq!(
        text,
        "demo asks for more than it is granted in this workspace, and runs without it until \
         then:\n\
         - embed:http://localhost:8766 (small): papote__request_permission adds it at once at \
         your approval level.\n\
         - program:bash (large): papote__request_permission asks the person on a card.\n\
         - network:https://x.example (small): blocked by the person; only they can unblock it, \
         in the plugin's settings."
    );
    assert_eq!(gaps_text("demo", &[]), None);
}

#[test]
fn a_file_gap_says_when_it_applies_and_a_long_list_is_counted() {
    let level = ApprovalLevel::preset(Preset::OnlyMostImportant);
    let sizes = RiskSizes::shipped();
    let files = gaps(
        "demo",
        &[item("files.write:${workspace}/out")],
        &[],
        &[],
        (&level, &[]),
        &sizes,
    );
    let text = gaps_text("demo", &files).unwrap();
    assert!(
        text.ends_with("\nA file item applies once the plugin restarts: papote__restart_plugin."),
        "{text}"
    );
    // A blocked file item cannot be added, so nothing is said of a restart.
    let blocked = gaps(
        "demo",
        &[item("files.write:${workspace}/out")],
        &[],
        &[item("files.write:${workspace}/out")],
        (&level, &[]),
        &sizes,
    );
    assert!(!gaps_text("demo", &blocked).unwrap().contains("restarts"));

    let many: Vec<Item> = (0..MAX_GAPS + 3)
        .map(|i| item(&format!("network:https://h{i}.example")))
        .collect();
    let found = gaps("demo", &many, &[], &[], (&level, &[]), &sizes);
    let text = gaps_text("demo", &found).unwrap();
    assert_eq!(
        text.lines().filter(|l| l.starts_with("- ")).count(),
        MAX_GAPS
    );
    assert!(
        text.contains(
            "\n…and 3 more, not listed: compare its manifest with papote__list_permissions."
        ),
        "{text}"
    );
}

#[test]
fn a_refusal_after_the_call_says_what_the_level_would_do() {
    let refusal = Refusal {
        plugin: GrantOwner::parse("demo").unwrap(),
        resource: RefusedResource::Program,
        target: "docker".into(),
        access: None,
    };
    let docker = refusal.item().unwrap();
    // The level asks: the card already shown is its answer, and the line is unchanged.
    assert_eq!(
        refusal_result(&refusal, &docker, Outcome::Card),
        refusal.tool_result()
    );
    assert_eq!(
        refusal_result(&refusal, &docker, Outcome::AtOnce),
        "refused by the sandbox: program docker. The person has been asked on a card, and you \
         need not wait for it: papote__request_permission { \"plugin\": \"demo\", \"item\": \
         \"program:docker\" } adds it at once at your approval level; then retry."
    );
    let refused = refusal_result(&refusal, &docker, Outcome::Refused);
    assert!(
        refused.starts_with("refused by the sandbox: program docker."),
        "{refused}"
    );
    assert!(
        refused.contains("your approval level refuses to add it yourself"),
        "{refused}"
    );
    assert!(!refused.contains("papote__request_permission"), "{refused}");
}

/// Judged for a request, as `outcome_declared` does, at `level`.
fn declared_at(level: &ApprovalLevel, text: &str, declared: bool) -> Outcome {
    outcome_declared(
        "demo",
        &item(text),
        declared,
        &[],
        &[],
        (level, &[]),
        &RiskSizes::shipped(),
    )
    .unwrap()
}

#[test]
fn any_program_is_large_for_a_request_even_one_off_the_list() {
    let level = ApprovalLevel::preset(Preset::OnlyMostImportant);
    for declared in [true, false] {
        assert_eq!(
            declared_at(&level, "program:ffmpeg", declared),
            Outcome::Card
        );
        assert_eq!(declared_at(&level, "program:rg", declared), Outcome::Card);
    }
    let sizes = RiskSizes::shipped();
    assert_eq!(
        sizes.size_of_grant_request(&item("program:ffmpeg"), true),
        Size::Large
    );
}

#[test]
fn a_host_or_secret_the_manifest_never_declared_is_large() {
    let level = ApprovalLevel::preset(Preset::OnlyMostImportant);
    for text in ["network:https://quay.io", "secret:git/token"] {
        assert_eq!(declared_at(&level, text, true), Outcome::AtOnce, "{text}");
        assert_eq!(declared_at(&level, text, false), Outcome::Card, "{text}");
    }
    // Only network, secret and program are widened: a small page stays small.
    let page = "page:https://example.org";
    assert_eq!(declared_at(&level, page, false), Outcome::AtOnce);
    let sizes = RiskSizes::shipped();
    let net = item("network:https://quay.io");
    assert_eq!(sizes.size_of_grant_request(&net, true), Size::Small);
    assert_eq!(sizes.size_of_grant_request(&net, false), Size::Large);
}
