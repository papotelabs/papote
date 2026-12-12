//! The workspace's avatar through `settings.set`: absent keeps it, `null` goes back to the
//! derived face, a figure, a custom figure or an image sets it; a bad one changes nothing.

use super::world;
use crate::conversation::{SettingsPatch, Workspace};
use crate::engine::EngineError;
use crate::fakes::block_on;
use crate::path;
use crate::store::Store;
use crate::view::{PatchOp, Topic};
use crate::workspace_avatar::{
    AvatarColouring, AvatarFigure, AvatarImageMime, AvatarPlace, WorkspaceAvatar,
};
use base64::Engine as _;
use serde_json::json;

fn avatar(a: Option<WorkspaceAvatar>) -> SettingsPatch {
    SettingsPatch {
        avatar: Some(a),
        ..Default::default()
    }
}

fn swan() -> WorkspaceAvatar {
    WorkspaceAvatar::Figure {
        figure: AvatarFigure::Swan,
        colouring: AvatarColouring::Honey,
    }
}

fn png(len: usize) -> WorkspaceAvatar {
    let mut bytes = b"\x89PNG\r\n\x1a\n".to_vec();
    bytes.resize(len, 0);
    WorkspaceAvatar::Image {
        mime: AvatarImageMime::Png,
        data: base64::engine::general_purpose::STANDARD.encode(bytes),
    }
}

/// A custom figure: the logo's square in the 13×13 frame, its parallelogram mirrored, with
/// `angle` for the first piece.
fn custom(angle: f64) -> WorkspaceAvatar {
    let places = [
        (6.5, 6.5, angle),
        (6.5, 6.5, -45.0),
        (2.5, 10.5, -90.0),
        (4.5, 4.5, 135.0),
        (6.5, 6.5, 45.0),
        (2.5, 6.5, -45.0),
        (9.3284, 8.5, 0.0),
    ];
    WorkspaceAvatar::Custom {
        colouring: AvatarColouring::Iris,
        places: places
            .into_iter()
            .enumerate()
            .map(|(i, (x, y, angle))| AvatarPlace {
                x,
                y,
                angle,
                mirrored: i == 6,
            })
            .collect(),
    }
}

/// The `set ["workspace", "avatar"]` ops published on the workspace's topic.
fn avatar_ops(w: &super::World) -> Vec<PatchOp> {
    let at = path!["workspace", "avatar"];
    w.sink
        .ops()
        .into_iter()
        .filter(|(t, op)| {
            *t == Topic::Workspace(w.slug.clone())
                && matches!(op, PatchOp::Set { path, .. } if *path == at)
        })
        .map(|(_, op)| op)
        .collect()
}

#[test]
fn an_avatar_is_saved_published_kept_and_cleared() {
    let w = world();
    block_on(w.engine.set_settings(&w.slug, &avatar(Some(swan())))).unwrap();
    let ws = block_on(w.store.workspace(&w.slug)).unwrap().unwrap();
    assert_eq!(ws.avatar, Some(swan()));
    let published = PatchOp::set(path!["workspace", "avatar"], &Some(swan()));
    assert!(
        w.sink
            .ops()
            .contains(&(Topic::Workspace(w.slug.clone()), published))
    );
    let entry = crate::workspace_entry::WorkspaceEntry {
        workspace: ws.clone(),
        plugins: Vec::new(),
    };
    let in_list = PatchOp::set(path!["workspaces", w.slug.to_string()], &entry);
    assert!(w.sink.ops().contains(&(Topic::Workspaces, in_list)));
    assert_eq!(avatar_ops(&w).len(), 1);

    // The same avatar again, or a patch without one, publishes no avatar and keeps it.
    block_on(w.engine.set_settings(&w.slug, &avatar(Some(swan())))).unwrap();
    let cap = SettingsPatch {
        max_steps_per_turn: Some(3),
        ..Default::default()
    };
    block_on(w.engine.set_settings(&w.slug, &cap)).unwrap();
    assert_eq!(avatar_ops(&w).len(), 1);
    let ws = block_on(w.store.workspace(&w.slug)).unwrap().unwrap();
    assert_eq!(ws.avatar, Some(swan()), "kept by a patch without it");

    // A custom figure replaces it, with its coordinates as sent.
    block_on(
        w.engine
            .set_settings(&w.slug, &avatar(Some(custom(-135.0)))),
    )
    .unwrap();
    let ws = block_on(w.store.workspace(&w.slug)).unwrap().unwrap();
    assert_eq!(ws.avatar, Some(custom(-135.0)));

    // An image replaces it; `null` goes back to the derived face.
    block_on(w.engine.set_settings(&w.slug, &avatar(Some(png(64))))).unwrap();
    let ws = block_on(w.store.workspace(&w.slug)).unwrap().unwrap();
    assert_eq!(ws.avatar, Some(png(64)));
    block_on(w.engine.set_settings(&w.slug, &avatar(None))).unwrap();
    let ws = block_on(w.store.workspace(&w.slug)).unwrap().unwrap();
    assert_eq!(ws.avatar, None);
    let cleared = PatchOp::set(path!["workspace", "avatar"], &None::<WorkspaceAvatar>);
    assert!(
        w.sink
            .ops()
            .contains(&(Topic::Workspace(w.slug.clone()), cleared))
    );
}

#[test]
fn a_bad_image_or_custom_figure_is_refused_and_changes_nothing() {
    let w = world();
    let wrong_magic = WorkspaceAvatar::Image {
        mime: AvatarImageMime::Jpeg,
        data: base64::engine::general_purpose::STANDARD.encode(b"\x89PNG\r\n\x1a\n"),
    };
    let too_large = png(crate::workspace_avatar::MAX_AVATAR_IMAGE_BYTES + 1);
    for (bad, message) in [
        (wrong_magic, "avatar.data is not image/jpeg data"),
        (too_large, "avatar image is larger than 256 KiB"),
        (
            custom(30.0),
            "avatar.places[0].angle must be a multiple of 45",
        ),
    ] {
        let patch = SettingsPatch {
            max_steps_per_turn: Some(7),
            avatar: Some(Some(bad)),
            ..Default::default()
        };
        let err = block_on(w.engine.set_settings(&w.slug, &patch)).unwrap_err();
        assert!(
            matches!(&err, EngineError::Invalid(m) if m == message),
            "{err:?}"
        );
    }
    let ws = block_on(w.store.workspace(&w.slug)).unwrap().unwrap();
    assert_ne!(ws.settings.max_steps_per_turn, 7);
    assert_eq!(ws.avatar, None);
    assert!(avatar_ops(&w).is_empty());
}

#[test]
fn the_patch_tells_absent_from_null_and_reads_both_kinds() {
    let keep: SettingsPatch = serde_json::from_value(json!({})).unwrap();
    assert_eq!(keep.avatar, None);
    let clear: SettingsPatch = serde_json::from_value(json!({ "avatar": null })).unwrap();
    assert_eq!(clear.avatar, Some(None));
    let figure = json!({ "avatar": { "kind": "figure", "figure": "swan", "colouring": "honey" } });
    let set: SettingsPatch = serde_json::from_value(figure.clone()).unwrap();
    assert_eq!(set.avatar, Some(Some(swan())));
    assert_eq!(serde_json::to_value(&set).unwrap(), figure);
    let image = json!({ "avatar": { "kind": "image", "mime": "image/webp", "data": "UklGRg==" } });
    let set: SettingsPatch = serde_json::from_value(image).unwrap();
    assert!(matches!(
        set.avatar,
        Some(Some(WorkspaceAvatar::Image {
            mime: AvatarImageMime::Webp,
            ..
        }))
    ));
    // Papote's own figure is not a value the patch reads.
    let papote = json!({ "avatar": { "kind": "figure", "figure": "papote", "colouring": "fig" } });
    assert!(serde_json::from_value::<SettingsPatch>(papote).is_err());
}

#[test]
fn a_workspace_saved_before_the_avatar_loads_without_one() {
    let old = json!({
        "slug": "dev",
        "name": "Dev",
        "settings": { "maxStepsPerTurn": 100, "maxCostPerTurn": 5.0 },
        "folder": null
    });
    let ws: Workspace = serde_json::from_value(old).unwrap();
    assert_eq!(ws.avatar, None);
}
