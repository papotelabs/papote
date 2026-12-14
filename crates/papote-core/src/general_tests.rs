use super::*;
use serde_json::json;

fn exact() -> AgentModel {
    AgentModel::Exact {
        provider: "anthropic".into(),
        model: "claude-haiku-4-5".into(),
    }
}

#[test]
fn a_file_reads_back_and_unknown_fields_are_ignored() {
    let s = GeneralSettings {
        new_workspaces_folder: Some("/w".into()),
        auto_title: Some(false),
        auto_title_model: Some(exact()),
        automation_concurrency: Some(4),
        automation_runs_kept: Some(10),
    };
    assert_eq!(parse(&to_text(&s)), Ok(s));
    assert_eq!(parse("{}"), Ok(GeneralSettings::default()));
    assert_eq!(
        parse(r#"{"newWorkspacesFolder":null,"autoTitle":null,"later":1}"#),
        Ok(GeneralSettings::default())
    );
    assert!(
        parse("{ newWorkspacesFolder")
            .unwrap_err()
            .contains(FILE_NAME)
    );
    // Saved by Notepad, with a byte order mark.
    let marked = concat!("\u{feff}", r#"{"newWorkspacesFolder":"/w"}"#);
    assert_eq!(
        parse(marked).unwrap().new_workspaces_folder.as_deref(),
        Some("/w")
    );
    // A file written before the auto title existed: on, by the fast tier.
    let old = parse(r#"{"newWorkspacesFolder":"/w"}"#).unwrap();
    assert!(old.auto_title_on());
    assert_eq!(old.title_model(), DEFAULT_TITLE_MODEL);
}

#[test]
fn the_folder_in_force_is_the_saved_one_else_the_default() {
    let mut view = GeneralSettings::default().view(Some("/home/me/Papote".into()));
    assert_eq!(view.new_workspaces_folder_now(), Some("/home/me/Papote"));
    view.new_workspaces_folder = Some("/w".into());
    assert_eq!(view.new_workspaces_folder_now(), Some("/w"));
}

#[test]
fn the_auto_title_is_on_by_the_fast_tier_unless_saved_otherwise() {
    let view = GeneralSettingsView::default();
    assert!(view.auto_title);
    assert_eq!(
        serde_json::to_value(&view).unwrap(),
        json!({
            "newWorkspacesFolder": null,
            "defaultNewWorkspacesFolder": null,
            "autoTitle": true,
            "autoTitleModel": { "kind": "tier", "tier": "fast" },
            "automationConcurrency": 2,
            "automationRunsKept": 5,
        })
    );
    let saved = GeneralSettings {
        auto_title: Some(false),
        auto_title_model: Some(exact()),
        ..Default::default()
    };
    let view = saved.view(None);
    assert!(!view.auto_title);
    assert_eq!(view.auto_title_model, exact());
}

#[test]
fn a_patch_keeps_what_it_does_not_name_and_null_puts_the_default_back() {
    let patch = |v: serde_json::Value| serde_json::from_value::<GeneralSetParams>(v).unwrap();
    let saved = GeneralSettings {
        new_workspaces_folder: Some("/w".into()),
        auto_title: Some(false),
        auto_title_model: Some(exact()),
        automation_concurrency: Some(4),
        automation_runs_kept: Some(10),
    };
    assert_eq!(saved.patched(&patch(json!({}))), saved);

    let on = saved.patched(&patch(json!({ "autoTitle": true })));
    assert_eq!(on.auto_title, Some(true));
    assert_eq!(on.new_workspaces_folder.as_deref(), Some("/w"));
    assert_eq!(on.auto_title_model, Some(exact()));

    let tier = patch(json!({ "autoTitleModel": { "kind": "tier", "tier": "balanced" } }));
    assert_eq!(
        saved.patched(&tier).title_model(),
        AgentModel::Tier {
            tier: Tier::Balanced
        }
    );

    let cleared = saved.patched(&patch(json!({
        "newWorkspacesFolder": null, "autoTitle": null, "autoTitleModel": null,
        "automationConcurrency": null, "automationRunsKept": null,
    })));
    assert_eq!(cleared, GeneralSettings::default());

    // An unknown field is refused rather than dropped: a typo never looks saved.
    assert!(serde_json::from_value::<GeneralSetParams>(json!({ "autotitle": false })).is_err());
    // Only what the patch names is written back.
    assert_eq!(
        serde_json::to_value(patch(json!({ "autoTitle": null }))).unwrap(),
        json!({ "autoTitle": null })
    );
}

#[test]
fn the_limits_of_automated_runs_default_to_2_and_5_and_stay_in_their_ranges() {
    let patch = |v: serde_json::Value| serde_json::from_value::<GeneralSetParams>(v).unwrap();
    let defaults = GeneralSettings::default();
    assert_eq!(defaults.automation_concurrency_now(), 2);
    assert_eq!(defaults.automation_runs_kept_now(), 5);

    let set = patch(json!({ "automationConcurrency": 8, "automationRunsKept": 1 }));
    assert_eq!(set.check(), Ok(()));
    let view = defaults.patched(&set).view(None);
    assert_eq!(
        (view.automation_concurrency, view.automation_runs_kept),
        (8, 1)
    );
    assert_eq!(patch(json!({ "automationRunsKept": null })).check(), Ok(()));

    for (bad, field) in [
        (
            json!({ "automationConcurrency": 0 }),
            "automationConcurrency",
        ),
        (
            json!({ "automationConcurrency": 9 }),
            "automationConcurrency",
        ),
        (json!({ "automationRunsKept": 0 }), "automationRunsKept"),
        (json!({ "automationRunsKept": 51 }), "automationRunsKept"),
    ] {
        let refused = patch(bad).check().unwrap_err();
        assert!(refused.starts_with(field), "{refused}");
    }
    // A file edited by hand to a number out of range is held within it.
    let edited = parse(r#"{"automationConcurrency":99,"automationRunsKept":0}"#).unwrap();
    assert_eq!(edited.automation_concurrency_now(), 8);
    assert_eq!(edited.automation_runs_kept_now(), 1);
}
