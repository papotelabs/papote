//! The editor's drafts (Test start, the live check), the env rule on a person's change of a
//! plugin's preset, and conversations marked with the title of the preset they start from.

use super::world;
use crate::choice::ChoicePatch;
use crate::engine::EngineError;
use crate::fakes::block_on;
use crate::prepared_template::TemplateSyntax;
use crate::presets::{PresetChange, PresetEdit, PresetId};
use serde_json::{Value, json};

fn change(v: Value) -> PresetChange {
    serde_json::from_value(v).unwrap()
}

fn with_plugins() -> super::World {
    let w = world();
    w.plugins.set_snapshot(crate::presets::tests::plugins());
    w
}

#[test]
fn a_change_of_a_plugins_preset_naming_env_is_refused_with_the_rule() {
    let w = with_plugins();
    let edit = PresetEdit {
        id: Some(PresetId::parse("files.review").unwrap()),
        preset: change(json!({ "prompt": "{{ env.HOME }}", "syntax": "jinja" })),
    };
    let err = block_on(w.engine.set_prepared(&w.slug, vec![edit])).unwrap_err();
    let EngineError::Invalid(message) = err else {
        panic!("expected Invalid, got {err:?}");
    };
    assert!(
        message.contains(
            "prepared conversation review of plugin files uses env.HOME: only your own \
             prepared conversations may read your machine's variables"
        ),
        "{message}"
    );
    let list = block_on(w.engine.prepared_list(&w.slug)).unwrap();
    assert!(!list.presets[1].edited, "nothing was stored");
}

#[test]
fn a_draft_is_a_new_own_preset_an_own_one_or_a_change_of_a_plugins() {
    let w = with_plugins();
    let draft = change(
        json!({ "places": ["start"], "title": "Mine", "syntax": "jinja",
                               "prompt": "{{ env.X }} {{ input.t }}",
                               "inputs": [{ "name": "t", "type": "text" }] }),
    );
    let (new, _) = block_on(w.engine.prepared_draft(&w.slug, None, &draft)).unwrap();
    assert_eq!(
        (new.id.as_str(), new.plugin.as_str()),
        ("own.1", "own"),
        "a new one takes the next number"
    );
    assert!(new.needs_dialog);
    assert_eq!(
        (new.uses.env.as_slice(), new.uses.input.as_slice()),
        (&["X".to_owned()][..], &["t".to_owned()][..])
    );

    let review = PresetId::parse("files.review").unwrap();
    let title = change(json!({ "title": "Look" }));
    let (over, _) = block_on(w.engine.prepared_draft(&w.slug, Some(&review), &title)).unwrap();
    assert_eq!(
        (over.title.as_str(), over.prompt.as_str(), over.syntax),
        ("Look", "Review {{ fact.path }}", TemplateSyntax::Jinja),
        "the draft over what the plugin ships"
    );
    assert_eq!(over.places, ["files.tree-row"]);

    for bad in ["place:start", "files.nope"] {
        let id = PresetId::parse(bad).unwrap();
        let err = block_on(w.engine.prepared_draft(&w.slug, Some(&id), &title)).unwrap_err();
        assert!(matches!(err, EngineError::Invalid(_)), "{bad}: {err:?}");
    }
    let own = PresetId::own(7);
    let (kept, _) = block_on(w.engine.prepared_draft(&w.slug, Some(&own), &draft)).unwrap();
    assert_eq!(kept.id, own);
    let list = block_on(w.engine.prepared_list(&w.slug)).unwrap();
    assert_eq!(list.presets.len(), 3, "a draft writes nothing");
}

#[test]
fn a_conversation_from_a_preset_keeps_its_title_and_no_more() {
    let w = with_plugins();
    let conv = block_on(w.engine.create_preset_conversation(
        &w.slug,
        &ChoicePatch::default(),
        None,
        "Review ticket",
    ))
    .unwrap();
    assert_eq!(conv.preset_title.as_deref(), Some("Review ticket"));
    let saved = block_on(w.engine.conversation(&conv.id)).unwrap();
    assert_eq!(saved.preset_title.as_deref(), Some("Review ticket"));
    let json = serde_json::to_value(&saved).unwrap();
    assert_eq!(json["presetTitle"], "Review ticket");
    let plain = block_on(w.engine.create_conversation_with(
        Some(&w.slug),
        &ChoicePatch::default(),
        None,
    ))
    .unwrap();
    let json = serde_json::to_value(&plain).unwrap();
    assert!(json.get("presetTitle").is_none(), "absent on any other");
}
