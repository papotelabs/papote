//! The call's shape, and how the card and the answer word a move.

use super::*;
use crate::permission_items::{ApprovalLevel, Preset, RiskSizes};

fn moved(from: Preset, to: Preset) -> LevelMove {
    LevelMove::of(
        &ApprovalLevel::preset(from),
        &ApprovalLevel::preset(to),
        &RiskSizes::shipped(),
    )
}

#[test]
fn the_call_takes_one_level_id() {
    assert_eq!(
        parse_set(&json!({ "level": " never " })),
        Ok(ApprovalMode::Never)
    );
    for bad in [
        json!({}),
        json!({ "level": "" }),
        json!({ "level": "Never ask" }),
        json!({ "level": "never", "conversation": "c_1" }),
        json!({ "level": 3 }),
    ] {
        let err = parse_set(&bad).unwrap_err();
        assert!(err.starts_with("invalid params: "), "{bad}: {err}");
    }
    let schema = set_conversation_level_schema();
    assert_eq!(schema["required"], json!(["level"]));
    assert_eq!(schema["additionalProperties"], false);
    assert!(SET_CONVERSATION_LEVEL_DESCRIPTION.contains("It applies at once"));
    assert!(!SET_CONVERSATION_LEVEL_DESCRIPTION.contains("next turn"));
    assert!(SET_CONVERSATION_LEVEL_DESCRIPTION.contains("papote__"));
    assert!(crate::permission_items::Act::parse(LEVEL_ACT).is_ok());
}

/// The tool is as large as the other set_* tools, so adding it to a conversation always asks,
/// and its act is large whatever the Risk sizes table says, so a level's rule on large acts
/// reaches it.
#[test]
fn the_tool_and_its_act_are_large() {
    use crate::permission_items::{Item, Size};
    let mut sizes = RiskSizes::shipped();
    let size = |sizes: &RiskSizes, text: &str| sizes.size_of(&Item::parse(text).unwrap());
    assert_eq!(
        size(&sizes, "tool:papote.set_conversation_level"),
        Size::Large
    );
    assert_eq!(
        size(&sizes, "tool.add:papote.set_conversation_level"),
        Size::Large
    );
    sizes.set(Item::parse("settings.change:*").unwrap(), Size::Small);
    assert_eq!(size(&sizes, LEVEL_ACT), Size::Large);
}

#[test]
fn an_unknown_level_is_refused_with_the_valid_ones() {
    let levels = [
        ("ask-every".to_owned(), "Ask every".to_owned()),
        ("never".to_owned(), "Never ask".to_owned()),
    ];
    assert_eq!(
        unknown_level(&ApprovalMode::new("lax").unwrap(), &levels),
        "unknown approval level \"lax\"; the levels: ask-every (Ask every), never (Never ask)"
    );
}

#[test]
fn the_card_says_before_after_what_stops_and_still_asks_and_that_it_applies_at_once() {
    let data = confirmation(&moved(Preset::OnlyMostImportant, Preset::NeverAsk));
    assert_eq!(data.source, ConfirmSource::Gate);
    assert_eq!(data.why, ConfirmWhy::GrantsReach, "it lets more through");
    assert_eq!(data.tool.as_deref(), Some(SET_CONVERSATION_LEVEL));
    assert_eq!(
        data.action,
        "Change this conversation's approval level to Never ask"
    );
    let d = &data.details;
    assert!(
        d.starts_with(
            "This conversation's approval level: **Only most important** → **Never ask**.\n"
        ),
        "{d}"
    );
    assert!(d.contains("**Stops asking: runs without a card**"), "{d}");
    assert!(d.contains("- deleting a workspace\n"), "{d}");
    assert!(d.contains("**Still asks, at every level**"), "{d}");
    assert!(d.contains("- linking an MCP server\n"), "{d}");
    assert!(
        d.ends_with(
            "It applies at once: this turn's next tool call, program, host or grant is judged \
             by Never ask, not Only most important."
        ),
        "{d}"
    );

    let stricter = confirmation(&moved(Preset::NeverAsk, Preset::AskEvery));
    assert_eq!(stricter.why, ConfirmWhy::ChangesWorkspace);
}

#[test]
fn the_answer_has_before_after_when_and_what_still_asks() {
    let m = moved(Preset::OnlyMostImportant, Preset::NeverAsk);
    let answer: Value = serde_json::from_str(&changed_text(&m, true)).unwrap();
    assert_eq!(
        answer["before"],
        json!({ "id": "important-only", "name": "Only most important" })
    );
    assert_eq!(
        answer["after"],
        json!({ "id": "never", "name": "Never ask" })
    );
    assert_eq!(answer["effectiveFrom"], "next act");
    assert_eq!(answer["asked"], true);
    assert!(
        answer["runningTurn"]
            .as_str()
            .unwrap()
            .starts_with("It applies at once")
    );
    let still = answer["stillAsks"].as_array().unwrap();
    assert!(still.contains(&json!("linking an MCP server")));
    assert!(!still.contains(&json!("giving a plugin a large permission")));
    assert!(
        answer["stopsAsking"]
            .as_array()
            .unwrap()
            .contains(&json!("giving a plugin a large permission"))
    );
    assert_eq!(
        unchanged_text(&moved(Preset::NeverAsk, Preset::NeverAsk)),
        "Nothing to change: this conversation is already on Never ask (never)."
    );
}
