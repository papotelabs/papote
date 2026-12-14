//! The shape of the two calls, and what `papote.get_security_settings` answers.

use super::*;
use crate::permission_items::{ALWAYS_LARGE_SETTINGS, Act, RiskSizes};
use crate::security_settings_plan::tests::now;
use crate::security_settings_read::{PERMISSIONS_NOTE, listed};
use serde_json::{Value, json};

fn item(text: &str) -> Item {
    Item::parse(text).unwrap()
}

#[test]
fn a_change_names_levels_sizes_permissions_and_secrets() {
    let change = parse_set(&json!({
        "approvalLevels": {
            "levels": [
                { "id": " mine ", "everythingElse": "deny", "rules": [
                    { "item": "program:bash", "state": "ask", "onceATurn": true },
                    { "item": "tool:*", "size": "medium-or-large", "state": "allow",
                      "onceATurn": true } ] },
                { "id": "never", "reset": true } ],
            "workspaceChanges": [
                { "level": "mine", "states": [ { "item": "tool:*", "size": "large",
                    "state": "deny" } ], "everythingElse": null },
                { "level": "never", "revert": true } ]
        },
        "riskSizes": { "rows": [ { "item": "program:bash", "size": "small" },
            { "item": "program:cargo", "size": null } ] },
        "papotePermissions": { "addPrograms": [" cargo ", "cargo"], "removeHosts": ["https://a.org"],
            "block": ["program:docker"] },
        "secrets": { "remove": [ { "plugin": "github", "id": "token" },
            { "plugin": "github", "id": "token" } ] }
    }))
    .unwrap();
    assert_eq!(change.levels.len(), 2);
    assert_eq!(change.levels[0].id, "mine");
    let LevelEdit::Rules {
        rules: Some(rules),
        everything_else,
    } = &change.levels[0].what
    else {
        panic!("{:?}", change.levels[0])
    };
    assert_eq!(*everything_else, Some(State::Deny));
    assert_eq!(rules[0].item, item("program:bash"));
    assert_eq!(
        (rules[0].size, rules[0].state),
        (SizeCondition::Any, State::Ask)
    );
    assert!(rules[0].once_a_turn);
    assert_eq!(rules[1].size, SizeCondition::MediumOrLarge);
    assert!(!rules[1].once_a_turn, "kept only on an Ask rule");
    assert_eq!(change.levels[1].what, LevelEdit::Reset);
    let OverrideEdit::Change {
        added,
        states: Some(states),
        everything_else,
    } = &change.workspace_levels[0].what
    else {
        panic!("{:?}", change.workspace_levels[0])
    };
    assert_eq!(*added, None, "not named: kept");
    assert_eq!(states[0].size, SizeCondition::Large);
    assert_eq!(*everything_else, Some(None), "null: as the level says");
    assert_eq!(change.workspace_levels[1].what, OverrideEdit::Revert);
    assert_eq!(
        change.sizes,
        [
            SizeChange {
                item: item("program:bash"),
                size: Some(Size::Small)
            },
            SizeChange {
                item: item("program:cargo"),
                size: None
            }
        ]
    );
    assert!(!change.reset_sizes);
    assert_eq!(change.permissions.add_programs, ["cargo"], "trimmed, once");
    assert_eq!(change.permissions.remove_network, ["https://a.org"]);
    assert_eq!(change.permissions.block, ["program:docker"]);
    assert_eq!(change.remove_secrets.len(), 1);

    let reset = parse_set(&json!({ "riskSizes": { "reset": true } })).unwrap();
    assert!(reset.reset_sizes && reset.sizes.is_empty());
}

#[test]
fn an_unknown_name_is_refused_with_the_valid_ones() {
    let rule = |rule: Value| {
        parse_set(&json!({ "approvalLevels": { "levels": [ { "id": "mine", "rules": [rule] } ] } }))
            .unwrap_err()
    };
    assert_eq!(
        rule(json!({ "item": "program:bash", "state": "maybe" })),
        "unknown state \"maybe\"; the states: allow, ask, deny"
    );
    assert_eq!(
        rule(json!({ "item": "program:bash", "size": "huge", "state": "ask" })),
        "unknown size condition \"huge\"; the size conditions: any, medium-or-large, large"
    );
    let kind = rule(json!({ "item": "teleport:mars", "state": "ask" }));
    assert!(
        kind.starts_with("unknown kind \"teleport\"") && kind.contains("program, files.read"),
        "{kind}"
    );
    assert!(rule(json!({ "item": "bash", "state": "ask" })).contains("kind:target"));
    assert_eq!(
        parse_set(
            &json!({ "riskSizes": { "rows": [ { "item": "program:bash", "size": "tiny" } ] } })
        )
        .unwrap_err(),
        "unknown size \"tiny\"; the sizes: small, medium, large"
    );
    assert_eq!(
        parse_get(&json!({ "sections": ["levels"] })).unwrap_err(),
        "unknown section \"levels\"; the sections: approvalLevels, riskSizes, \
         papotePermissions, secrets"
    );
}

#[test]
fn a_call_that_says_nothing_or_too_much_is_refused() {
    let level = |level: Value| json!({ "approvalLevels": { "levels": [level] } });
    let workspace = |change: Value| json!({ "approvalLevels": { "workspaceChanges": [change] } });
    let rows = |rows: Value| json!({ "riskSizes": { "rows": rows } });
    for bad in [
        json!({}),
        json!({ "riskSizes": {} }),
        json!({ "appearance": { "theme": "dark" } }),
        level(json!({ "id": "mine" })),
        level(json!({ "id": " ", "reset": true })),
        level(json!({ "id": "mine", "reset": true, "everythingElse": "ask" })),
        level(json!({ "id": "mine", "name": "Renamed" })),
        level(
            json!({ "id": "mine", "rules": [ { "item": "program:bash", "state": "ask",
            "sizes": "large" } ] }),
        ),
        json!({ "approvalLevels": { "levels": [ { "id": "mine", "reset": true },
            { "id": "mine", "everythingElse": "ask" } ] } }),
        workspace(json!({ "level": "mine" })),
        workspace(json!({ "level": "mine", "revert": true, "added": [] })),
        workspace(
            json!({ "level": "mine", "states": [ { "item": "tool:*", "state": "ask",
            "onceATurn": true } ] }),
        ),
        json!({ "riskSizes": { "reset": true, "rows": [ { "item": "program:bash",
            "size": "small" } ] } }),
        rows(json!([ { "item": "program:bash" } ])),
        rows(json!([ { "item": "program:bash", "size": "small" },
            { "item": "program:bash", "size": "large" } ])),
        json!({ "papotePermissions": { "addPrograms": [" "] } }),
        json!({ "papotePermissions": { "programs": ["cargo"] } }),
        json!({ "secrets": { "remove": [ { "plugin": "github", "id": " " } ] } }),
        // A value is never set through the tool: there is no field for one.
        json!({ "secrets": { "set": [ { "plugin": "github", "id": "token", "value": "x" } ] } }),
        json!({ "secrets": { "remove": [ { "plugin": "github", "id": "token", "value": "x" } ] } }),
    ] {
        let refusal = parse_set(&bad).unwrap_err();
        assert!(refusal.starts_with("invalid params: "), "{bad}: {refusal}");
    }
    // A grant takes the size of what it wraps: it has no row.
    let grant = rows(json!([ { "item": "plugin.grant:git:program:git", "size": "small" } ]));
    assert!(parse_set(&grant).unwrap_err().contains("no row of its own"));
    assert!(parse_get(&json!({ "all": true })).is_err());
}

#[test]
fn the_read_names_its_sections_in_the_tools_order() {
    assert_eq!(parse_get(&json!({})).unwrap(), Area::ALL);
    assert_eq!(parse_get(&Value::Null).unwrap(), Area::ALL);
    assert_eq!(parse_get(&json!({ "sections": [] })).unwrap(), Area::ALL);
    assert_eq!(
        parse_get(&json!({ "sections": ["secrets", "riskSizes", "secrets"] })).unwrap(),
        [Area::RiskSizes, Area::Secrets]
    );
}

#[test]
fn the_schemas_name_what_the_parser_reads() {
    let schema = set_security_settings_schema();
    let names = |v: &Value| -> Vec<String> {
        let mut names: Vec<String> = v.as_object().unwrap().keys().cloned().collect();
        names.sort_unstable();
        names
    };
    let properties = &schema["properties"];
    assert_eq!(
        names(properties),
        [
            "approvalLevels",
            "papotePermissions",
            "riskSizes",
            "secrets"
        ]
    );
    assert_eq!(schema["additionalProperties"], false);
    let levels = &properties["approvalLevels"]["properties"];
    assert_eq!(names(levels), ["levels", "workspaceChanges"]);
    let level = &levels["levels"]["items"];
    assert_eq!(
        names(&level["properties"]),
        ["everythingElse", "id", "reset", "rules"]
    );
    let rule = &level["properties"]["rules"]["items"];
    assert_eq!(
        names(&rule["properties"]),
        ["item", "onceATurn", "size", "state"]
    );
    assert_eq!(
        rule["properties"]["state"]["enum"],
        json!(["allow", "ask", "deny"])
    );
    assert_eq!(
        rule["properties"]["size"]["enum"],
        json!(["any", "medium-or-large", "large"])
    );
    assert_eq!(
        names(&levels["workspaceChanges"]["items"]["properties"]),
        ["added", "everythingElse", "level", "revert", "states"]
    );
    assert_eq!(
        names(&properties["riskSizes"]["properties"]),
        ["reset", "rows"]
    );
    assert_eq!(
        names(&properties["papotePermissions"]["properties"]),
        [
            "addHosts",
            "addPrograms",
            "block",
            "removeHosts",
            "removePrograms",
            "unblock"
        ]
    );
    // Removing a value is offered; setting one is not.
    assert_eq!(names(&properties["secrets"]["properties"]), ["remove"]);
    assert_eq!(
        names(&properties["secrets"]["properties"]["remove"]["items"]["properties"]),
        ["id", "plugin"]
    );
    assert_eq!(
        get_security_settings_schema()["properties"]["sections"]["items"]["enum"],
        json!([
            "approvalLevels",
            "riskSizes",
            "papotePermissions",
            "secrets"
        ])
    );
    for text in [
        GET_SECURITY_SETTINGS_DESCRIPTION,
        SET_SECURITY_SETTINGS_DESCRIPTION,
    ] {
        assert!(text.contains("papote__"), "tools are named as on the wire");
    }
    assert!(SET_SECURITY_SETTINGS_DESCRIPTION.contains("only when the person asked"));
    assert!(SET_SECURITY_SETTINGS_DESCRIPTION.contains("at every approval level"));
    assert!(GET_SECURITY_SETTINGS_DESCRIPTION.contains("never a value"));
    // Each area is an act the level judges, and a large one whatever the table says.
    let sizes = RiskSizes::empty();
    for (area, setting) in Area::ALL.into_iter().zip(ALWAYS_LARGE_SETTINGS) {
        assert_eq!(area.as_str(), setting);
        let act = Act::parse(&area.act()).unwrap();
        assert_eq!(sizes.size_of(act.item()), Size::Large, "{}", area.act());
    }
    assert_eq!(Area::RiskSizes.act(), "settings.change:riskSizes");
}

#[test]
fn the_list_shows_each_section_as_its_settings_page_does_and_never_a_value() {
    let mut now = now();
    now.sizes.set(item("program:bash"), Size::Small);
    now.sizes.set(item("program:cargo"), Size::Large);
    now.sizes.remove(&item("program:sh"));
    now.overrides = vec![crate::permission_items::LevelOverride {
        level: "mine".into(),
        everything_else: Some(State::Ask),
        ..Default::default()
    }];
    let read: Value = serde_json::from_str(&listed(&now, "mine", &Area::ALL)).unwrap();

    let levels = &read["approvalLevels"];
    assert_eq!(levels["conversationLevel"], "mine");
    assert_eq!(levels["lockedRulesFirst"][0]["item"], "plugin.grant:*");
    assert_eq!(levels["lockedRulesFirst"][0]["size"], "large");
    let ids: Vec<&str> = levels["levels"]
        .as_array()
        .unwrap()
        .iter()
        .map(|l| l["id"].as_str().unwrap())
        .collect();
    assert_eq!(
        ids,
        ["ask-every", "ask-large", "important-only", "never", "mine"]
    );
    let mine = &levels["levels"][4];
    assert_eq!(mine["builtIn"], false);
    assert_eq!(levels["levels"][0]["builtIn"], true);
    assert_eq!(
        mine["rules"],
        json!([ { "item": "program:bash", "state": "ask" },
            { "item": "tool:git.push", "state": "deny" } ])
    );
    assert_eq!(mine["everythingElse"], "allow");
    assert_eq!(
        levels["workspaceChanges"],
        json!([ { "level": "mine", "added": [], "states": [], "everythingElse": "ask" } ])
    );

    let sizes = &read["riskSizes"];
    let row = |text: &str| {
        let rows = sizes["rows"].as_array().unwrap().iter();
        rows.clone().find(|r| r["item"] == text).cloned()
    };
    assert_eq!(
        row("program:bash"),
        Some(json!({ "item": "program:bash", "size": "small", "papotes": "large" }))
    );
    assert_eq!(
        row("program:cargo"),
        Some(json!({ "item": "program:cargo", "size": "large", "papotes": "no row" }))
    );
    assert_eq!(
        row("program:zsh"),
        Some(json!({ "item": "program:zsh", "size": "large" }))
    );
    assert_eq!(
        sizes["removed"],
        json!([ { "item": "program:sh", "papotes": "large" } ])
    );
    assert_eq!(sizes["kindDefaults"]["program"], "medium");
    assert_eq!(sizes["kindDefaults"]["network"], "small");
    assert!(sizes["kindDefaults"].get("plugin.grant").is_none());
    assert_eq!(sizes["declaredByPlugins"], json!({ "git.push": "large" }));
    assert_eq!(sizes["alwaysLarge"][1], "settings.change:riskSizes");

    // Read elsewhere: said, not repeated.
    assert_eq!(read["papotePermissions"], PERMISSIONS_NOTE);
    assert!(PERMISSIONS_NOTE.contains("papote__list_permissions"));

    let secrets = &read["secrets"];
    assert_eq!(
        secrets["store"],
        json!({ "mode": "vault", "locked": false, "vaultAvailable": true, "created": true })
    );
    assert_eq!(
        secrets["plugins"],
        json!([ { "plugin": "github", "name": "GitHub", "secrets": [
            { "id": "token", "label": "Token", "set": true },
            { "id": "other", "label": "Other", "set": false } ] } ])
    );
    assert_eq!(secrets["undeclared"], json!(["secret:mcp/docs.token"]));

    // One section, and what an engine without the store answers.
    now.secrets = None;
    let one: Value = serde_json::from_str(&listed(&now, "mine", &[Area::Secrets])).unwrap();
    assert_eq!(
        one,
        json!({ "secrets": "the secret store is not available here" })
    );
}
