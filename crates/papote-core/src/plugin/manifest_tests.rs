//! `plugin.json`: a valid manifest, and each kind of refusal.

use super::contribute::Side;
use super::manifest::{BackendKind, ManifestError, parse};
use serde_json::{Value, json};

fn valid() -> Value {
    json!({
        "$schema": "https://papote.dev/schema/plugin/1.json",
        "id": "demo",
        "name": "Demo",
        "description": "Rolls dice.",
        "category": "Examples",
        "version": "0.1.0",
        "api": 1,
        "power": true,
        "backend": { "kind": "native", "run": ["node", "backend/main.ts"], "windows": ["node.exe", "backend/main.ts"] },
        "permissions": { "programs": { "always": ["node>=22.6"] } },
        "contribute": {
            "shell.tab": [{ "id": "dice", "title": "Dice", "icon": "dices", "view": "views/tab.js" }],
            "shell.status": [{ "id": "rolls", "handler": "status", "side": "left" }],
            "conversation.card": [{ "kind": "dice", "view": "cards/dice.js" }],
            "shell.command": [{ "id": "roll", "title": "Roll", "handler": "roll" }],
            "files.save.transform": [{ "handler": "format", "priority": 50 }]
        },
        "tools": ["roll_dice"]
    })
}

fn with(edit: impl FnOnce(&mut Value)) -> Result<super::manifest::Manifest, ManifestError> {
    let mut v = valid();
    edit(&mut v);
    parse(&v.to_string())
}

fn invalid_text(edit: impl FnOnce(&mut Value)) -> String {
    match with(edit) {
        Err(ManifestError::Invalid(t)) => t,
        other => panic!("expected Invalid, got {other:?}"),
    }
}

#[test]
fn a_valid_manifest() {
    let m = with(|_| {}).unwrap();
    assert_eq!(m.id.as_str(), "demo");
    assert_eq!(m.api, 1);
    let backend = m.backend.unwrap();
    assert_eq!(backend.argv("linux"), ["node", "backend/main.ts"]);
    assert_eq!(backend.argv("windows")[0], "node.exe");
    assert_eq!(m.contribute.tabs[0].view, "views/tab.js");
    assert_eq!(m.contribute.status[0].side, Side::Left);
    assert_eq!(m.contribute.cards[0].kind, "dice");
    assert_eq!(m.contribute.commands[0].id, "roll");
    assert!(m.contribute.other.contains_key("files.save.transform"));
    assert_eq!(m.contribute.views().len(), 2);
}

#[test]
fn the_plugin_icon_is_read_defaults_to_none_and_is_checked() {
    assert_eq!(with(|_| {}).unwrap().icon, None);
    let m = with(|v| v["icon"] = json!("folder")).unwrap();
    assert_eq!(m.icon.as_deref(), Some("folder"));
    for bad in ["Folder", "", "a b", "../x.svg", "x.png/y"] {
        let text = invalid_text(|v| v["icon"] = json!(bad));
        assert!(text.contains("icon"), "{bad:?}: {text}");
    }
}

fn good_mark() -> Value {
    json!({
        "colouring": "honey",
        "pieces": [
            { "tone": "accent", "points": [[8, 0], [16, 8], [8, 16], [0, 8]] },
            { "tone": "ink", "points": [[2.5, 2.5], [13.5, 2.5], [13.5, 13.5], [2.5, 13.5]] },
            { "tone": "ground", "points": [[6, 6], [10, 6], [10, 10], [6, 10]] }
        ]
    })
}

#[test]
fn the_plugin_mark_is_read_and_absent_by_default() {
    use super::mark::MarkTone;
    use crate::workspace_avatar::AvatarColouring;
    assert_eq!(with(|_| {}).unwrap().mark, None);
    let m = with(|v| v["mark"] = good_mark()).unwrap();
    assert!(m.warnings.is_empty(), "{:?}", m.warnings);
    let mark = m.mark.unwrap();
    assert_eq!(mark.colouring, AvatarColouring::Honey);
    assert_eq!(mark.pieces.len(), 3);
    assert_eq!(mark.pieces[0].tone, MarkTone::Accent);
    assert_eq!(mark.pieces[2].tone, MarkTone::Ground);
    assert_eq!(mark.pieces[1].points[0], [2.5, 2.5]);
    for colouring in ["fig", "lagoon", "sage", "iris", "honey", "papote"] {
        let m = with(|v| {
            v["mark"] = good_mark();
            v["mark"]["colouring"] = json!(colouring);
        })
        .unwrap();
        assert!(m.mark.is_some(), "{colouring}");
    }
}

#[test]
fn a_bad_mark_is_dropped_with_a_warning_and_never_refuses_the_plugin() {
    let tri = json!([[0, 0], [16, 0], [8, 16]]);
    let too_many_points: Vec<Value> = (0..17).map(|_| json!([1, 1])).collect();
    let cases: Vec<(&str, Value)> = vec![
        ("not an object", json!("honey")),
        (
            "unknown colouring",
            json!({ "colouring": "pink", "pieces": [{ "tone": "ink", "points": tri }] }),
        ),
        (
            "missing colouring",
            json!({ "pieces": [{ "tone": "ink", "points": tri }] }),
        ),
        (
            "unknown key",
            json!({ "colouring": "fig", "extra": 1, "pieces": [{ "tone": "ink", "points": tri }] }),
        ),
        (
            "unknown piece key",
            json!({ "colouring": "fig", "pieces": [{ "tone": "ink", "points": tri, "fill": "red" }] }),
        ),
        ("no pieces", json!({ "colouring": "fig", "pieces": [] })),
        (
            "13 pieces",
            json!({ "colouring": "fig", "pieces": (0..13).map(|_| json!({ "tone": "ink", "points": tri })).collect::<Vec<_>>() }),
        ),
        (
            "unknown tone",
            json!({ "colouring": "fig", "pieces": [{ "tone": "red", "points": tri }] }),
        ),
        (
            "2 points",
            json!({ "colouring": "fig", "pieces": [{ "tone": "ink", "points": [[0, 0], [1, 1]] }] }),
        ),
        (
            "17 points",
            json!({ "colouring": "fig", "pieces": [{ "tone": "ink", "points": too_many_points }] }),
        ),
        (
            "x over 16",
            json!({ "colouring": "fig", "pieces": [{ "tone": "ink", "points": [[0, 0], [16.5, 0], [8, 16]] }] }),
        ),
        (
            "negative",
            json!({ "colouring": "fig", "pieces": [{ "tone": "ink", "points": [[0, 0], [-1, 0], [8, 16]] }] }),
        ),
        (
            "a point of 3 numbers",
            json!({ "colouring": "fig", "pieces": [{ "tone": "ink", "points": [[0, 0, 0], [16, 0], [8, 16]] }] }),
        ),
        (
            "a text coordinate",
            json!({ "colouring": "fig", "pieces": [{ "tone": "ink", "points": [["0", 0], [16, 0], [8, 16]] }] }),
        ),
    ];
    for (name, mark) in cases {
        let m = with(|v| v["mark"] = mark).unwrap_or_else(|e| panic!("{name}: refused: {e}"));
        assert_eq!(m.mark, None, "{name}");
        assert!(
            m.warnings
                .iter()
                .any(|w| w.starts_with("mark: ") && w.ends_with("dropped")),
            "{name}: {:?}",
            m.warnings
        );
    }
    // The point of a mark is a finite number: JSON cannot spell NaN, so a null is the case.
    let m = with(|v| {
        v["mark"] = good_mark();
        v["mark"]["pieces"][0]["points"][0] = json!([null, 0]);
    })
    .unwrap();
    assert_eq!(m.mark, None);
    assert_eq!(m.warnings.len(), 1, "{:?}", m.warnings);
}

#[test]
fn not_strict_json() {
    let text = valid().to_string();
    let with_comma = format!("{},}}", &text[..text.len() - 1]);
    assert!(matches!(parse(&with_comma), Err(ManifestError::Syntax(_))));
    let comment = format!("// hi\n{text}");
    assert!(matches!(parse(&comment), Err(ManifestError::Syntax(_))));
}

#[test]
fn unknown_and_missing_keys() {
    let unknown = with(|v| v["colour"] = json!("teal"));
    assert!(matches!(unknown, Err(ManifestError::Syntax(t)) if t.contains("colour")));
    let missing = with(|v| {
        v.as_object_mut().unwrap().remove("version");
    });
    assert!(matches!(missing, Err(ManifestError::Syntax(t)) if t.contains("version")));
    let typo = invalid_text(|v| v["contribute"]["shell.tab"][0]["veiw"] = json!("x.js"));
    assert!(typo.contains("veiw"), "{typo}");
}

#[test]
fn unsupported_api() {
    let e = with(|v| v["api"] = json!(2));
    assert_eq!(
        e,
        Err(ManifestError::UnsupportedApi {
            found: 2,
            supported: vec![1]
        })
    );
}

#[test]
fn bad_identity() {
    assert!(invalid_text(|v| v["id"] = json!("papote")).contains("reserved"));
    assert!(invalid_text(|v| v["id"] = json!("Demo")).contains("lowercase"));
    assert!(invalid_text(|v| v["id"] = json!("a__b")).contains("__"));
    assert!(invalid_text(|v| v["version"] = json!("1.0")).contains("semver"));
    assert!(invalid_text(|v| v["name"] = json!(" ")).contains("name"));
}

#[test]
fn bad_backend() {
    assert!(invalid_text(|v| v["backend"]["run"] = json!([])).contains("empty"));
    let undeclared = invalid_text(|v| v["backend"]["run"] = json!(["python", "main.py"]));
    assert!(undeclared.contains("programs.always"), "{undeclared}");
    let outside = invalid_text(|v| v["backend"]["run"] = json!(["../bin/x"]));
    assert!(outside.contains(".."), "{outside}");
    assert!(with(|v| v["backend"]["run"] = json!(["./bin/demo"])).is_ok());
    let no_backend = invalid_text(|v| {
        v.as_object_mut().unwrap().remove("backend");
    });
    assert!(no_backend.contains("handler"), "{no_backend}");
}

#[test]
fn bad_contributions() {
    let unknown = invalid_text(|v| v["contribute"]["shell.sidebar"] = json!([{}]));
    assert!(unknown.contains("unknown core slot"), "{unknown}");
    let not_a_slot = invalid_text(|v| v["contribute"]["tab"] = json!([{}]));
    assert!(not_a_slot.contains("not a slot id"), "{not_a_slot}");
    let both = invalid_text(|v| v["contribute"]["shell.status"][0]["view"] = json!("v.js"));
    assert!(both.contains("either"), "{both}");
    let neither = invalid_text(|v| {
        v["contribute"]["shell.status"][0]
            .as_object_mut()
            .unwrap()
            .remove("handler");
    });
    assert!(neither.contains("either"), "{neither}");
    let dup = invalid_text(|v| {
        let tab = v["contribute"]["shell.tab"][0].clone();
        v["contribute"]["shell.tab"] = json!([tab.clone(), tab]);
    });
    assert!(dup.contains("twice"), "{dup}");
    let path = invalid_text(|v| v["contribute"]["shell.tab"][0]["view"] = json!("../x.js"));
    assert!(path.contains("relative"), "{path}");
    let handler =
        invalid_text(|v| v["contribute"]["shell.status"][0]["handler"] = json!("tools/call"));
    assert!(handler.contains("handler"), "{handler}");
    let kind = invalid_text(|v| v["contribute"]["conversation.card"][0]["kind"] = json!("Dice"));
    assert!(kind.contains("card kind"), "{kind}");
    let side = invalid_text(|v| v["contribute"]["shell.status"][0]["side"] = json!("top"));
    assert!(side.contains("top"), "{side}");
}

#[test]
fn when_setting_names_a_declared_setting() {
    let when = json!({ "setting": { "showRolls": true } });
    let undeclared = invalid_text(|v| v["contribute"]["shell.tab"][0]["when"] = when.clone());
    assert!(undeclared.contains("showRolls"), "{undeclared}");
    let declared = with(|v| {
        v["contribute"]["shell.tab"][0]["when"] = when;
        v["settings"] = json!({ "showRolls": { "type": "boolean", "default": true } });
    });
    assert!(declared.is_ok(), "{declared:?}");
}

#[test]
fn a_new_slot_handler_needs_a_backend() {
    let text = invalid_text(|v| {
        let c = v["contribute"].as_object_mut().unwrap();
        c.remove("shell.status");
        c.remove("shell.command");
        c.insert(
            "shell.link".into(),
            json!([{ "scheme": "dice", "handler": "resolve" }]),
        );
        v.as_object_mut().unwrap().remove("backend");
        v["permissions"] = json!({});
    });
    assert!(text.contains("backend"), "{text}");
}

#[test]
fn a_manifest_claiming_the_papote_scheme_is_refused() {
    let text = invalid_text(|v| {
        v["contribute"]["shell.link"] = json!([{ "scheme": "papote", "handler": "resolve" }]);
    });
    assert!(text.contains("reserved"), "{text}");
}

#[test]
fn a_reserved_command_key_loads_with_a_warning() {
    let m = with(|v| v["contribute"]["shell.command"][0]["keys"] = json!("Mod+K")).unwrap();
    assert!(m.contribute.commands[0].keys.0.is_empty());
    assert!(
        m.warnings.iter().any(|w| w.contains("reserved")),
        "{:?}",
        m.warnings
    );
}

#[test]
fn bad_permissions() {
    let net = invalid_text(|v| v["permissions"]["network"] = json!(["ftp://x"]));
    assert!(net.contains("network"), "{net}");
    let prog = invalid_text(|v| v["permissions"]["programs"]["always"] = json!(["node~22"]));
    assert!(prog.contains("programs"), "{prog}");
    let unknown = with(|v| v["permissions"]["camera"] = json!(true));
    assert!(matches!(unknown, Err(ManifestError::Syntax(t)) if t.contains("camera")));
}

#[test]
fn an_argv_without_kind_native_is_refused_naming_the_fix() {
    // The default kind is wasm; a native plugin runs unsandboxed, so it must say so.
    let m = with(|_| {}).unwrap();
    assert_eq!(m.backend.unwrap().kind(), BackendKind::Native);
    for field in ["run", "windows", "macos", "linux"] {
        let text = invalid_text(|v| {
            v["backend"] = json!({ field: ["node", "main.js"] });
        });
        assert!(text.contains("\"kind\": \"native\""), "{field}: {text}");
    }
}

#[test]
fn a_wasm_backend_names_a_component() {
    let wasm = |backend: Value| {
        with(|v| {
            v["backend"] = backend;
            v["permissions"] = json!({});
        })
    };
    let m = wasm(json!({ "kind": "wasm", "component": "backend/plugin.wasm" })).unwrap();
    let b = m.backend.unwrap();
    assert_eq!(b.kind(), BackendKind::Wasm);
    assert_eq!(b.component.as_deref(), Some("backend/plugin.wasm"));
    // Without `kind`, a component alone is wasm: the default kind.
    let m = wasm(json!({ "component": "plugin.wasm" })).unwrap();
    assert_eq!(m.backend.unwrap().kind(), BackendKind::Wasm);
    // An explicit native backend keeps its argv.
    let m = with(|v| v["backend"]["kind"] = json!("native")).unwrap();
    assert_eq!(m.backend.unwrap().kind(), BackendKind::Native);
}

#[test]
fn a_backend_whose_kind_and_keys_disagree_is_refused() {
    let wasm = |backend: Value| {
        invalid_text(|v| {
            v["backend"] = backend;
            v["permissions"] = json!({});
        })
    };
    let no_component = wasm(json!({ "kind": "wasm" }));
    assert!(no_component.contains("component"), "{no_component}");
    let with_run = wasm(json!({ "kind": "wasm", "component": "p.wasm", "run": ["./x"] }));
    assert!(with_run.contains("run"), "{with_run}");
    let both = wasm(json!({ "component": "p.wasm", "run": ["./x"] }));
    assert!(both.contains("\"kind\": \"native\""), "{both}");
    let native_component = wasm(json!({ "kind": "native", "component": "p.wasm" }));
    assert!(native_component.contains("component"), "{native_component}");
    let native_no_run = wasm(json!({ "kind": "native" }));
    assert!(native_no_run.contains("run"), "{native_no_run}");
    let outside = wasm(json!({ "component": "../p.wasm" }));
    assert!(outside.contains(".."), "{outside}");
    let empty = wasm(json!({}));
    assert!(empty.contains("component"), "{empty}");
    let os_only = wasm(json!({ "kind": "wasm", "component": "p.wasm", "windows": ["./x"] }));
    assert!(os_only.contains("windows"), "{os_only}");
    let unknown = with(|v| v["backend"]["kind"] = json!("docker"));
    assert!(
        matches!(unknown, Err(ManifestError::Syntax(_))),
        "{unknown:?}"
    );
}

#[test]
fn only_a_power_plugin_has_a_native_backend() {
    // The same native backend without `power`: refused, naming the fix.
    let why = invalid_text(|v| {
        v.as_object_mut().map(|o| o.remove("power"));
    });
    assert!(
        why.contains("only a power plugin") && why.contains("\"power\": true"),
        "{why}"
    );
    let why = invalid_text(|v| v["power"] = json!(false));
    assert!(why.contains("only a power plugin"), "{why}");
    // With it, read and said.
    assert!(with(|_| {}).is_ok_and(|m| m.power));
    // A wasm plugin needs no `power`, and is not one unless it says so.
    let m = with(|v| {
        v.as_object_mut().map(|o| o.remove("power"));
        v["backend"] = json!({ "kind": "wasm", "component": "p.wasm" });
        v["permissions"] = json!({});
    })
    .unwrap();
    assert!(!m.power);
    // `power` is a boolean, not any value.
    let text = with(|v| v["power"] = json!("yes"));
    assert!(matches!(text, Err(ManifestError::Syntax(_))), "{text:?}");
}

#[test]
fn confirm_marks_the_four_reasons_and_refuses_others() {
    use super::manifest::ConfirmReason;
    let m = with(|v| {
        v["tools"] = json!(["push", "drop", "share", "write_note"]);
        v["confirm"] = json!({ "push": "outside-workspace", "drop": "hard-to-undo",
            "share": "grants-reach", "write_note": "changes-workspace" });
    })
    .unwrap();
    let marks: Vec<(&str, ConfirmReason)> =
        m.confirm.iter().map(|(t, r)| (t.as_str(), *r)).collect();
    assert_eq!(
        marks,
        [
            ("drop", ConfirmReason::HardToUndo),
            ("push", ConfirmReason::OutsideWorkspace),
            ("share", ConfirmReason::GrantsReach),
            ("write_note", ConfirmReason::ChangesWorkspace)
        ]
    );
    assert!(with(|v| v["confirm"] = json!({ "roll_dice": "reversible" })).is_err());
}

#[test]
fn the_papote_range_is_read_and_checked_against_a_version() {
    let m = with(|v| v["papote"] = json!(">=0.3 <0.5")).unwrap();
    assert_eq!(m.papote.as_deref(), Some(">=0.3 <0.5"));
    assert_eq!(m.papote_fault("0.4.2"), None);
    assert_eq!(
        m.papote_fault("0.5.0").as_deref(),
        Some("it needs Papote >=0.3 <0.5, and this is 0.5.0")
    );
    assert_eq!(
        with(|_| {}).unwrap().papote_fault("9.9.9"),
        None,
        "no range: any"
    );
    let text = invalid_text(|v| v["papote"] = json!("soon"));
    assert!(text.contains("papote: range \"soon\""), "{text}");
}
