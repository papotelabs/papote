//! `settings.set` against hostile patches: values at and past each bound, costs that are not
//! a positive amount, and a bad field among good ones, which must change and tell nothing.

use super::world;
use crate::conversation::{
    ACTIVITY_KEEP_DAYS_RANGE, ACTIVITY_MAX_ENTRIES_RANGE, INSTRUCTIONS_MAX_BYTES_RANGE,
    PLUGIN_IDLE_MINUTES_RANGE, READ_PAGE_MAX_BYTES_RANGE, SettingsPatch,
};
use crate::engine::EngineError;
use crate::fakes::block_on;
use crate::path;
use crate::store::Store;
use crate::view::{PatchOp, Topic};
use crate::workspace_avatar::{AvatarImageMime, WorkspaceAvatar};
use std::ops::RangeInclusive;

type Field = fn(u32) -> SettingsPatch;

fn ranged() -> [(&'static str, RangeInclusive<u32>, Field); 5] {
    [
        ("activityKeepDays", ACTIVITY_KEEP_DAYS_RANGE, |v| {
            SettingsPatch {
                activity_keep_days: Some(v),
                ..Default::default()
            }
        }),
        ("activityMaxEntries", ACTIVITY_MAX_ENTRIES_RANGE, |v| {
            SettingsPatch {
                activity_max_entries: Some(v),
                ..Default::default()
            }
        }),
        ("pluginIdleMinutes", PLUGIN_IDLE_MINUTES_RANGE, |v| {
            SettingsPatch {
                plugin_idle_minutes: Some(v),
                ..Default::default()
            }
        }),
        ("instructionsMaxBytes", INSTRUCTIONS_MAX_BYTES_RANGE, |v| {
            SettingsPatch {
                instructions_max_bytes: Some(v),
                ..Default::default()
            }
        }),
        ("readPageMaxBytes", READ_PAGE_MAX_BYTES_RANGE, |v| {
            SettingsPatch {
                read_page_max_bytes: Some(v),
                ..Default::default()
            }
        }),
    ]
}

fn invalid(err: EngineError, name: &str) {
    assert!(
        matches!(&err, EngineError::Invalid(m) if m.contains(name)),
        "{name}: {err:?}"
    );
}

#[test]
fn each_ranged_field_takes_its_bounds_and_refuses_past_them() {
    let w = world();
    for (name, range, patch) in ranged() {
        for ok in [*range.start(), *range.end()] {
            block_on(w.engine.set_settings(&w.slug, &patch(ok)))
                .unwrap_or_else(|e| panic!("{name} = {ok}: {e:?}"));
        }
        let mut past = vec![range.end() + 1, u32::MAX];
        if let Some(below) = range.start().checked_sub(1) {
            past.push(below);
        }
        for bad in past {
            invalid(
                block_on(w.engine.set_settings(&w.slug, &patch(bad))).unwrap_err(),
                name,
            );
        }
    }
}

#[test]
fn a_cost_that_is_neither_zero_nor_a_positive_amount_is_refused() {
    let w = world();
    let capped = SettingsPatch {
        max_cost_per_turn: Some(5.0),
        ..Default::default()
    };
    block_on(w.engine.set_settings(&w.slug, &capped)).unwrap();
    for cost in [-1.0, 1e-7, f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
        let patch = SettingsPatch {
            max_cost_per_turn: Some(cost),
            ..Default::default()
        };
        invalid(
            block_on(w.engine.set_settings(&w.slug, &patch)).unwrap_err(),
            "maxCostPerTurn",
        );
    }
    let ws = block_on(w.store.workspace(&w.slug)).unwrap().unwrap();
    assert_eq!(ws.settings.max_cost_per_turn, 5.0);
    // 0, and -0 with it, is no cap; -0 is kept as 0.
    let minus_zero = SettingsPatch {
        max_cost_per_turn: Some(-0.0),
        ..Default::default()
    };
    block_on(w.engine.set_settings(&w.slug, &minus_zero)).unwrap();
    let ws = block_on(w.store.workspace(&w.slug)).unwrap().unwrap();
    assert!(ws.settings.max_cost_per_turn.to_bits() == 0.0f64.to_bits());
}

#[test]
fn a_cost_above_the_maximum_is_refused_and_the_stored_cap_stays() {
    let w = world();
    let set = |cost| SettingsPatch {
        max_cost_per_turn: Some(cost),
        ..Default::default()
    };
    block_on(w.engine.set_settings(&w.slug, &set(5.0))).unwrap();
    for cost in [1e20, 10000.01] {
        invalid(
            block_on(w.engine.set_settings(&w.slug, &set(cost))).unwrap_err(),
            "maxCostPerTurn",
        );
    }
    let ws = block_on(w.store.workspace(&w.slug)).unwrap().unwrap();
    assert_eq!(ws.settings.max_cost_per_turn, 5.0);
    block_on(w.engine.set_settings(&w.slug, &set(10000.0))).unwrap();
    let ws = block_on(w.store.workspace(&w.slug)).unwrap().unwrap();
    assert_eq!(ws.settings.max_cost_per_turn, 10000.0);
}

#[test]
fn one_bad_field_among_good_ones_changes_and_tells_nothing() {
    let w = world();
    let before = block_on(w.store.workspace(&w.slug)).unwrap().unwrap();
    let ops_before = w.sink.ops().len();
    let good_then_bad = SettingsPatch {
        max_steps_per_turn: Some(3),
        max_cost_per_turn: Some(1.0),
        plugin_idle_minutes: Some(5),
        own_working_folder_by_default: Some(!before.settings.own_working_folder_by_default),
        folder: Some(Some("/work".into())),
        read_page_max_bytes: Some(1),
        ..Default::default()
    };
    invalid(
        block_on(w.engine.set_settings(&w.slug, &good_then_bad)).unwrap_err(),
        "readPageMaxBytes",
    );
    let bad_avatar = SettingsPatch {
        max_steps_per_turn: Some(3),
        folder: Some(Some("/work".into())),
        avatar: Some(Some(WorkspaceAvatar::Image {
            mime: AvatarImageMime::Png,
            data: "not base64 at all!".into(),
        })),
        ..Default::default()
    };
    assert!(matches!(
        block_on(w.engine.set_settings(&w.slug, &bad_avatar)).unwrap_err(),
        EngineError::Invalid(_)
    ));
    let after = block_on(w.store.workspace(&w.slug)).unwrap().unwrap();
    assert_eq!(after, before);
    assert_eq!(w.sink.ops().len(), ops_before, "nothing published");
    assert!(w.plugins.folders().is_empty() && w.plugins.idle_stops().is_empty());
}

#[test]
fn an_unchanged_avatar_is_not_checked_again_nor_republished() {
    // Setting the avatar the workspace already has is no change: nothing to check or publish.
    let w = world();
    let same = SettingsPatch {
        avatar: Some(None),
        ..Default::default()
    };
    block_on(w.engine.set_settings(&w.slug, &same)).unwrap();
    let republished = PatchOp::set(path!["workspace", "avatar"], &None::<WorkspaceAvatar>);
    assert!(
        !w.sink
            .ops()
            .contains(&(Topic::Workspace(w.slug.clone()), republished))
    );
}
