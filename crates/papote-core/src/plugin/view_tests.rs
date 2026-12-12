//! What a plugin's status value is held to before it is published to every window.

use super::*;
use serde_json::json;

#[test]
fn a_value_is_cut_to_its_bounds() {
    let v = StatusValue::from_plugin(json!({
        "text": "t".repeat(200),
        "tooltip": "a".repeat(MAX_STATUS_TOOLTIP + 10),
        "icon": "activity",
        "link": "/w/dev/monitor",
    }));
    let Ok(v) = v else {
        panic!("{v:?}");
    };
    assert_eq!(v.text.chars().count(), MAX_STATUS_TEXT);
    assert_eq!(
        v.tooltip.map(|t| t.chars().count()),
        Some(MAX_STATUS_TOOLTIP)
    );
    assert_eq!(v.icon.as_deref(), Some("activity"));
    assert_eq!(v.link.as_deref(), Some("/w/dev/monitor"));
}

/// A tooltip may break lines; nothing else may hold a control character, and no field a bidi
/// control, which could make it read other than it is.
#[test]
fn control_and_bidi_characters_refuse_the_value() {
    for bad in [
        json!({ "text": "a\u{1B}[31mb" }),
        json!({ "text": "a\nb" }),
        json!({ "text": "a\u{202E}b" }),
        json!({ "text": "a\u{200F}b" }),
        json!({ "text": "a\u{061C}b" }),
        json!({ "text": "a", "tooltip": "a\u{2066}b" }),
        json!({ "text": "a", "tooltip": "a\u{7}b" }),
        json!({ "text": "a", "link": "/w/a\u{202E}b" }),
    ] {
        assert!(StatusValue::from_plugin(bad.clone()).is_err(), "{bad}");
    }
    let lines = StatusValue::from_plugin(json!({ "text": "a", "tooltip": "one\ntwo" }));
    assert!(lines.is_ok(), "{lines:?}");
}

#[test]
fn an_icon_is_a_lucide_name_or_the_plugins_svg() {
    for ok in ["triangle-alert", "icons/die.svg"] {
        let v = StatusValue::from_plugin(json!({ "text": "a", "icon": ok }));
        assert!(v.is_ok(), "{ok}: {v:?}");
    }
    for bad in ["Dices", "../../x.svg", "a b", &"x".repeat(5_000)] {
        let v = StatusValue::from_plugin(json!({ "text": "a", "icon": bad }));
        assert!(v.is_err(), "{bad}");
    }
}

/// A link too long to be a route is drawn without it, as the shell draws a link it refuses.
#[test]
fn a_link_too_long_is_dropped() {
    let long = format!("/{}", "a".repeat(MAX_STATUS_LINK));
    let v = StatusValue::from_plugin(json!({ "text": "a", "link": long }));
    assert_eq!(v.map(|v| v.link), Ok(None));
}
