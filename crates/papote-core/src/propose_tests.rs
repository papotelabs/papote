//! `papote.propose_plugin`: argument checks, the card read from the manifest, the plan it
//! shows, and the result texts.

use super::*;
use crate::plugin::manifest::parse;
use crate::plugin::unusable::HostHome;
use serde_json::json;

fn manifest(id: &str, extra: Value) -> Manifest {
    let mut m = json!({ "id": id, "name": format!("{id} name"), "version": "1.2.0", "api": 1,
        "description": "Does things." });
    if let (Some(m), Some(extra)) = (m.as_object_mut(), extra.as_object()) {
        m.extend(extra.clone());
    }
    parse(&m.to_string()).unwrap()
}

#[test]
fn arguments_are_checked() {
    let ok = parse_propose(&json!({ "id": "demo", "reason": "Rolls dice." })).unwrap();
    assert_eq!(ok.id, "demo");
    for bad in [
        json!({ "id": "demo" }),
        json!({ "reason": "x" }),
        json!({ "id": "demo", "reason": "   " }),
        json!({ "id": "demo", "reason": "x".repeat(REASON_MAX + 1) }),
        json!({ "id": "demo", "reason": "x", "permissions": { "network": ["*"] } }),
        json!({ "id": 5, "reason": "x" }),
        json!("demo"),
        Value::Null,
    ] {
        let e = parse_propose(&bad).unwrap_err();
        assert!(e.starts_with("invalid params"), "{bad}: {e}");
    }
    // Exactly the limit, counted in characters, not bytes.
    assert!(parse_propose(&json!({ "id": "demo", "reason": "é".repeat(REASON_MAX) })).is_ok());
    // Trimmed, then counted and kept: the card shows what was checked.
    let padded = format!("  {}\n", "é".repeat(REASON_MAX));
    let kept = parse_propose(&json!({ "id": "demo", "reason": padded })).unwrap();
    assert_eq!(kept.reason, "é".repeat(REASON_MAX));
}

#[test]
fn the_card_is_read_from_the_manifests() {
    let dep = manifest(
        "git",
        json!({ "permissions": { "programs": { "always": ["git>=2.40"] } } }),
    );
    let target = manifest(
        "app",
        json!({
            "tools": ["roll"],
            "agents": ["agents/*.md"],
            "permissions": { "network": ["https://example.com"] },
            "contribute": { "files.save.transform": [{ "id": "fmt", "handler": "format" }, { "handler": "x" }] }
        }),
    );
    let data = AddPluginData::of(
        &[&dep, &target],
        "To format files.",
        &HostPlace::os_only(),
        &RiskSizes::shipped(),
    )
    .unwrap();
    assert_eq!(data.id, "app");
    assert_eq!(data.version, "1.2.0");
    assert_eq!(data.lends.tools, ["roll"]);
    assert_eq!(data.lends.agents, ["agents/*.md"]);
    let names: Vec<_> = data
        .lends
        .contributions
        .iter()
        .map(|c| c.name.clone())
        .collect();
    assert_eq!(names, [Some("fmt".into()), None]);
    assert_eq!(data.requires.len(), 1);
    assert_eq!(data.requires[0].id, "git");
    assert_eq!(data.permissions, target.permissions);
    assert_eq!(
        data.fallback(),
        "Proposal to add app name 1.2.0: To format files."
    );
    // The plan the card shows is the one Add must match.
    assert_eq!(
        data.shown_plan(),
        AddPlan::of(&[&dep, &target], &HostPlace::os_only())
    );
    assert!(AddPluginData::of(&[], "x", &HostPlace::os_only(), &RiskSizes::shipped()).is_none());

    // The record round-trips, and rejects unknown keys.
    let value = serde_json::to_value(&data).unwrap();
    assert_eq!(
        serde_json::from_value::<AddPluginData>(value.clone()).unwrap(),
        data
    );
    let mut extra = value;
    extra["granted"] = json!(true);
    assert!(serde_json::from_value::<AddPluginData>(extra).is_err());
}

#[test]
fn result_texts_follow_the_wiki() {
    let m = manifest("app", json!({}));
    let data = AddPluginData::of(&[&m], "r", &HostPlace::os_only(), &RiskSizes::shipped()).unwrap();
    let out = |decision, reason: Option<&str>, also: &[&str]| AddPluginOutcome {
        decision,
        reason: reason.map(str::to_owned),
        also_added: also.iter().map(|s| s.to_string()).collect(),
    };
    assert_eq!(
        result_text(&data, &out(AddDecision::Added, None, &[])),
        (
            "Added: app 1.2.0. Its tools are available from your next step.".into(),
            false
        )
    );
    let (text, _) = result_text(&data, &out(AddDecision::Added, None, &["git"]));
    assert!(
        text.ends_with("Also added, as it requires them: git."),
        "{text}"
    );
    assert_eq!(
        result_text(&data, &out(AddDecision::Declined, Some("  "), &[])),
        ("Declined by the person: no reason given.".into(), false)
    );
    assert_eq!(
        result_text(&data, &out(AddDecision::Declined, Some("not now"), &[])).0,
        "Declined by the person: not now."
    );
    assert_eq!(
        result_text(&data, &out(AddDecision::Failed, Some("busy"), &[])),
        ("install failed: busy".into(), true)
    );
}

#[test]
fn the_card_and_its_plan_flag_roots_unusable_here_with_why() {
    use crate::plugin::permissions::HostOs;
    let roots = json!({ "backend": { "component": "plugin.wasm" }, "permissions": { "files": {
        "read": ["/opt/tool", "C:/tools", "${home}", "${home}/.gitconfig"]
    } } });
    let dep = manifest("git", roots.clone());
    let target = manifest("app", roots);
    // The desktop layout: the app data inside the home, so `${home}` reaches it.
    let base = std::path::PathBuf::from(if cfg!(windows) { "C:/u" } else { "/u" });
    let place = HostPlace {
        os: HostOs::current(),
        app_data: Some(base.join("benard").join("AppData").join("papote")),
        home: HostHome::At(base.join("benard")),
        workspace_has_folder: None,
    };
    let data = AddPluginData::of(&[&dep, &target], "x", &place, &RiskSizes::shipped()).unwrap();
    let os_root = match HostOs::current() {
        HostOs::Windows => "/opt/tool",
        HostOs::Unix => "C:/tools",
    };
    let expected = json!([
        { "root": os_root, "reason": "os" },
        { "root": "${home}", "reason": "appData" },
    ]);
    assert_eq!(serde_json::to_value(&data.unusable_here).unwrap(), expected);
    assert_eq!(
        serde_json::to_value(&data.requires[0].unusable_here).unwrap(),
        expected
    );
    let value = serde_json::to_value(&data).unwrap();
    assert_eq!(value["unusableHere"], expected);
    // A card written before the field existed still reads, and its plan still matches.
    let mut old = value;
    old.as_object_mut().unwrap().remove("unusableHere");
    old["requires"][0]
        .as_object_mut()
        .unwrap()
        .remove("unusableHere");
    let old: AddPluginData = serde_json::from_value(old).unwrap();
    assert!(old.unusable_here.is_empty());
    assert_ne!(old.shown_plan(), AddPlan::of(&[&dep, &target], &place));
    assert!(
        old.shown_plan()
            .same_grants(&AddPlan::of(&[&dep, &target], &place))
    );
}

#[test]
fn the_schema_takes_any_id_and_sends_to_the_search() {
    let schema = propose_plugin_schema();
    let id = &schema["properties"]["id"];
    assert!(
        id.get("enum").is_none(),
        "a source's plugin is proposed too: {id}"
    );
    assert_eq!(id["description"], ID_DESCRIPTION);
    assert!(ID_DESCRIPTION.contains("papote__search_plugins"));
    assert_eq!(id["minLength"], 1);
    assert_eq!(schema["required"], json!(["id", "reason"]));
}

#[test]
fn a_plugin_not_installed_shows_its_listing_and_where_it_is_installed_from() {
    use crate::plugin::offers::OfferedPlugin;
    let offer = OfferedPlugin::fake("git", "Git", "Commit and push.", "Papote (built in)");
    let data = AddPluginData::to_install(&offer, "To commit.");
    assert_eq!(
        (data.id.as_str(), data.name.as_str(), data.version.as_str()),
        ("git", "Git", "1.0.0")
    );
    assert_eq!(data.description, "Commit and push.");
    assert_eq!(
        data.permissions,
        Permissions::default(),
        "unknown before the package"
    );
    assert!(data.requires.is_empty() && data.lends.tools.is_empty());
    let from = data.install.as_ref().unwrap();
    assert_eq!(from.source.as_str(), "catalogue-test");
    assert_eq!(from.source_name, "Papote (built in)");
    assert_eq!(
        data.fallback(),
        "Proposal to add Git 1.0.0 (installed from Papote (built in) first): To commit."
    );
    let wire = serde_json::to_value(&data).unwrap();
    assert_eq!(
        wire["install"],
        json!({ "source": "catalogue-test", "sourceName": "Papote (built in)" })
    );
    // A card saved before `install` existed reads as an installed plugin's.
    let mut old = wire.clone();
    old.as_object_mut().unwrap().remove("install");
    let old: AddPluginData = serde_json::from_value(old).unwrap();
    assert!(old.install.is_none());
}
