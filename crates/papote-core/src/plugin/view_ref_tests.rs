use super::*;
use crate::plugin::manifest::{Manifest, parse};
use serde_json::{Value, json};

fn manifest(contribute: Value) -> Result<Manifest, String> {
    manifest_asking(contribute, json!(["browser", "browser.person"]))
}

fn manifest_asking(contribute: Value, host: Value) -> Result<Manifest, String> {
    let text = json!({ "id": "browser", "name": "Browser", "version": "0.1.0", "api": 1,
        "contribute": contribute, "permissions": { "host": host } })
    .to_string();
    parse(&text).map_err(|e| e.to_string())
}

#[test]
fn acting_for_the_person_needs_browser_person() {
    let tab = json!({ "shell.tab": [{ "id": "browser", "title": "Browser",
        "view": "dist/tab.js", "actsForPerson": true }] });
    let why = manifest_asking(tab.clone(), json!(["browser"]))
        .err()
        .unwrap_or_default();
    assert!(
        why.contains("shell.tab:browser is `actsForPerson`") && why.contains("browser.person"),
        "{why}"
    );
    let alone = manifest_asking(json!({}), json!(["browser.person"]));
    assert!(
        alone
            .as_ref()
            .is_err_and(|e| e.contains("needs \"browser\" too")),
        "{alone:?}"
    );
    assert!(manifest_asking(tab, json!(["browser", "browser.person"])).is_ok());
}

#[test]
fn terminal_person_lets_a_view_act_for_the_person_and_needs_terminal() {
    let tab = json!({ "shell.tab": [{ "id": "terminal", "title": "Terminal",
        "view": "dist/tab.js", "actsForPerson": true }] });
    assert!(manifest_asking(tab.clone(), json!(["terminal", "terminal.person"])).is_ok());
    let neither = manifest_asking(tab.clone(), json!(["terminal"]));
    assert!(
        neither
            .as_ref()
            .is_err_and(|e| e.contains("shell.tab:terminal is `actsForPerson`")
                && e.contains("\"browser.person\", \"terminal.person\" or \"run.person\"")),
        "{neither:?}"
    );
    let alone = manifest_asking(tab, json!(["terminal.person"]));
    assert!(
        alone
            .as_ref()
            .is_err_and(|e| e.contains("\"terminal.person\" needs \"terminal\" too")),
        "{alone:?}"
    );
}

#[test]
fn run_person_lets_a_view_act_for_the_person_and_needs_run() {
    let tab = json!({ "shell.tab": [{ "id": "runner", "title": "Runner",
        "view": "dist/tab.js", "actsForPerson": true }] });
    assert!(manifest_asking(tab.clone(), json!(["run", "run.person"])).is_ok());
    let neither = manifest_asking(tab.clone(), json!(["run"]));
    assert!(
        neither
            .as_ref()
            .is_err_and(|e| e.contains("shell.tab:runner is `actsForPerson`")),
        "{neither:?}"
    );
    let alone = manifest_asking(tab, json!(["run.person"]));
    assert!(
        alone
            .as_ref()
            .is_err_and(|e| e.contains("\"run.person\" needs \"run\" too")),
        "{alone:?}"
    );
}

fn views() -> Value {
    json!({
        "shell.tab": [
            { "id": "browser", "title": "Browser", "view": "dist/tab.js", "actsForPerson": true },
            { "id": "notes", "title": "Notes", "view": "dist/notes.js" }
        ],
        "shell.pane": [{ "id": "side", "title": "Side", "bar": "tab:browser",
            "view": "dist/pane.js", "actsForPerson": true }],
        "shell.viewer": [{ "id": "html", "title": "HTML", "match": { "glob": ["*.html"] },
            "view": "dist/viewer.js" }],
        "shell.status": [{ "id": "dot", "view": "dist/dot.js", "actsForPerson": true }],
        "conversation.card": [{ "kind": "browser.shot", "view": "dist/card.js" }],
        "dash.panel": [{ "id": "clock", "view": "dist/clock.js" }]
    })
}

fn view(text: &str) -> Result<ViewRef, String> {
    ViewRef::parse(text)
}

#[test]
fn a_view_ref_is_a_slot_then_an_id() -> Result<(), String> {
    let v = view("shell.tab:browser")?;
    assert_eq!((v.slot(), v.id()), ("shell.tab", "browser"));
    assert_eq!(v.to_string(), "shell.tab:browser");
    assert_eq!(view("conversation.card:wiki.page")?.id(), "wiki.page");
    for bad in [
        "",
        "browser",
        "shell.tab",
        "shell.tab:",
        ":browser",
        "tab:browser",
        ".tab:x",
        "shell.:x",
        "shell.tab:a:b",
        "shell.tab:a b",
        "shell.tab:a\n",
    ] {
        assert!(view(bad).is_err(), "{bad:?} was accepted");
    }
    assert!(view(&format!("shell.tab:{}", "a".repeat(200))).is_err());
    Ok(())
}

#[test]
fn a_view_ref_is_a_string_in_json() -> Result<(), String> {
    let v: ViewRef = serde_json::from_value(json!("shell.pane:side")).map_err(|e| e.to_string())?;
    assert_eq!(v.slot(), "shell.pane");
    assert_eq!(
        serde_json::to_value(&v).map_err(|e| e.to_string())?,
        json!("shell.pane:side")
    );
    assert!(serde_json::from_value::<ViewRef>(json!("nope")).is_err());
    Ok(())
}

#[test]
fn only_the_views_marked_act_for_the_person() -> Result<(), String> {
    let m = manifest(views())?;
    let acts = |text: &str| -> Result<bool, String> { m.contribute.acts_for_person(&view(text)?) };
    assert!(acts("shell.tab:browser")?);
    assert!(acts("shell.pane:side")?);
    assert!(acts("shell.status:dot")?);
    assert!(!acts("shell.tab:notes")?);
    assert!(!acts("shell.viewer:html")?);
    assert!(!acts("conversation.card:browser.shot")?);
    assert!(!acts("dash.panel:clock")?);
    Ok(())
}

#[test]
fn a_view_the_manifest_does_not_declare_is_refused() -> Result<(), String> {
    let m = manifest(views())?;
    for text in [
        "shell.tab:other",
        "shell.pane:browser",
        "conversation.card:other",
        "dash.panel:other",
        "dash.other:clock",
        "shell.widget:clock",
        "shell.command:browser",
        "shell.link:browser",
    ] {
        let refused = m.contribute.acts_for_person(&view(text)?);
        assert_eq!(
            refused,
            Err(format!("the plugin declares no view {text}")),
            "{text}"
        );
    }
    Ok(())
}

#[test]
fn a_declared_widget_is_a_view_that_does_not_act_for_the_person() -> Result<(), String> {
    let mut v = views();
    v["shell.widget"] =
        json!([{ "id": "clock", "view": "dist/widget.js", "props": { "zone": "string" } }]);
    let m = manifest(v)?;
    assert_eq!(
        m.contribute.acts_for_person(&view("shell.widget:clock")?),
        Ok(false)
    );
    assert!(
        m.contribute
            .acts_for_person(&view("shell.widget:other")?)
            .is_err()
    );
    Ok(())
}

#[test]
fn a_handler_status_item_has_no_view_to_act_for_the_person() -> Result<(), String> {
    let refused = manifest(json!({
        "shell.status": [{ "id": "dot", "handler": "dot", "actsForPerson": true }]
    }));
    let why = refused.err().unwrap_or_default();
    assert!(why.contains("`actsForPerson` needs a `view`"), "{why}");
    let item = serde_json::from_value(json!({ "id": "dot", "handler": "dot" }))
        .map_err(|e| e.to_string())?;
    let c = Contributions {
        status: vec![item],
        ..Contributions::default()
    };
    assert!(c.acts_for_person(&view("shell.status:dot")?).is_err());
    Ok(())
}

#[test]
fn a_card_cannot_act_for_the_person() {
    let refused = manifest(json!({
        "conversation.card": [{ "kind": "k", "view": "dist/card.js", "actsForPerson": true }]
    }));
    assert!(refused.is_err());
}

#[test]
fn the_field_is_left_out_of_json_when_false() -> Result<(), String> {
    let m = manifest(views())?;
    let tabs = serde_json::to_value(&m.contribute.tabs).map_err(|e| e.to_string())?;
    assert_eq!(tabs[0]["actsForPerson"], json!(true));
    assert!(tabs[1].get("actsForPerson").is_none());
    Ok(())
}
