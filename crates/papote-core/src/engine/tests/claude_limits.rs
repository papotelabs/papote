//! Claude Code's four limits through `settings.set`: defaults, bounds, all-or-nothing, and the
//! value a segment is started with.

use super::outside::cc;
use super::outside_fake::Do;
use super::world;
use crate::claude_limits::SegmentLimits;
use crate::conversation::{SettingsPatch, Workspace, WorkspaceSettings};
use crate::engine::EngineError;
use crate::fakes::block_on;
use crate::ids::WorkspaceSlug;
use crate::store::Store;
use serde_json::json;
use std::time::Duration;

fn patch(start: Option<u32>, idle: Option<u32>, max: Option<u32>) -> SettingsPatch {
    SettingsPatch {
        claude_start_seconds: start,
        claude_idle_minutes: idle,
        claude_max_processes: max,
        ..Default::default()
    }
}

fn memory(mb: u32) -> SettingsPatch {
    SettingsPatch {
        claude_max_memory_mb: Some(mb),
        ..Default::default()
    }
}

#[test]
fn the_defaults_are_todays_values_and_old_workspaces_load_them() {
    let s = WorkspaceSettings::default();
    assert_eq!(
        (
            s.claude_start_seconds,
            s.claude_idle_minutes,
            s.claude_max_processes
        ),
        (60, 10, 0)
    );
    let old = json!({
        "slug": "dev",
        "name": "Dev",
        "settings": { "maxStepsPerTurn": 7, "maxCostPerTurn": 2.0 }
    });
    let ws: Workspace = serde_json::from_value(old).unwrap();
    assert_eq!(ws.settings.claude_start_seconds, 60);
    let out = serde_json::to_value(&ws.settings).unwrap();
    assert_eq!(out["claudeIdleMinutes"], 10);
    assert_eq!(out["claudeMaxProcesses"], 0, "no limit by default");
    assert_eq!(ws.settings.claude_max_memory_mb, 4096);
    assert_eq!(out["claudeMaxMemoryMb"], 4096);
    let limits = SegmentLimits::default();
    assert_eq!(limits.start_timeout, Duration::from_secs(60));
    assert_eq!(limits.idle_timeout, Duration::from_secs(600));
    assert_eq!(limits.max_processes, None, "no limit by default");
    assert_eq!(limits.max_memory, 4096 * 1024 * 1024);
}

#[test]
fn zero_processes_is_no_limit_and_one_to_sixteen_are_limits() {
    assert_eq!(SegmentLimits::new(60, 10, 0, 4096).max_processes, None);
    for n in [1u32, 4, 16] {
        let limit = SegmentLimits::new(60, 10, n, 4096).max_processes;
        assert_eq!(limit.map(|l| l.get()), Some(n as usize));
    }
}

#[test]
fn the_memory_cap_takes_its_bounds_and_refuses_beyond_them() {
    let w = world();
    for mb in [512, 32_768, 2048] {
        let s = block_on(w.engine.set_settings(&w.slug, &memory(mb))).unwrap();
        assert_eq!(s.claude_max_memory_mb, mb);
    }
    for mb in [0, 511, 32_769] {
        match block_on(w.engine.set_settings(&w.slug, &memory(mb))).unwrap_err() {
            EngineError::Invalid(m) => {
                assert_eq!(m, "claudeMaxMemoryMb must be from 512 to 32768");
            }
            other => panic!("{other:?}"),
        }
    }
    // A good field beside a bad memory cap is not applied either.
    let both = SettingsPatch {
        claude_max_processes: Some(8),
        claude_max_memory_mb: Some(100),
        ..Default::default()
    };
    assert!(block_on(w.engine.set_settings(&w.slug, &both)).is_err());
    let ws = block_on(w.store.workspace(&w.slug)).unwrap().unwrap();
    assert_eq!(ws.settings.claude_max_memory_mb, 2048);
    assert_eq!(ws.settings.claude_max_processes, 0);
}

#[test]
fn values_are_saved_and_their_bounds_are_allowed() {
    let w = world();
    for p in [
        patch(Some(5), Some(1), Some(1)),
        patch(Some(600), Some(240), Some(16)),
        // A limit taken off again: 0 is a value like the others.
        patch(Some(5), Some(1), Some(0)),
        patch(Some(90), Some(20), Some(2)),
    ] {
        let s = block_on(w.engine.set_settings(&w.slug, &p)).unwrap();
        assert_eq!(
            (
                s.claude_start_seconds,
                s.claude_idle_minutes,
                s.claude_max_processes
            ),
            (
                p.claude_start_seconds.unwrap(),
                p.claude_idle_minutes.unwrap(),
                p.claude_max_processes.unwrap()
            )
        );
    }
    let ws = block_on(w.store.workspace(&w.slug)).unwrap().unwrap();
    assert_eq!(ws.settings.claude_max_processes, 2);
}

#[test]
fn out_of_range_values_are_refused_and_change_nothing() {
    let w = world();
    let bad = [
        ("claudeStartSeconds", patch(Some(4), None, None)),
        ("claudeStartSeconds", patch(Some(601), None, None)),
        ("claudeIdleMinutes", patch(None, Some(0), None)),
        ("claudeIdleMinutes", patch(None, Some(241), None)),
        ("claudeMaxProcesses", patch(None, None, Some(17))),
        // A good field beside a bad one is not applied either.
        ("claudeMaxProcesses", patch(Some(30), None, Some(99))),
    ];
    for (name, p) in bad {
        match block_on(w.engine.set_settings(&w.slug, &p)).unwrap_err() {
            EngineError::Invalid(m) => assert!(m.contains(name), "{m}"),
            other => panic!("{other:?}"),
        }
    }
    match block_on(w.engine.set_settings(&w.slug, &patch(None, None, Some(17)))).unwrap_err() {
        EngineError::Invalid(m) => {
            assert_eq!(m, "claudeMaxProcesses must be from 0 (no limit) to 16");
        }
        other => panic!("{other:?}"),
    }
    let ws = block_on(w.store.workspace(&w.slug)).unwrap().unwrap();
    assert_eq!(ws.settings, WorkspaceSettings::default());
}

#[test]
fn the_patch_reads_the_keys() {
    let p: SettingsPatch = serde_json::from_value(
        json!({ "claudeStartSeconds": 30, "claudeIdleMinutes": 5, "claudeMaxProcesses": 3 }),
    )
    .unwrap();
    assert_eq!(p, patch(Some(30), Some(5), Some(3)));
    let p: SettingsPatch = serde_json::from_value(json!({ "claudeMaxMemoryMb": 8192 })).unwrap();
    assert_eq!(p, memory(8192));
    assert!(serde_json::from_value::<SettingsPatch>(json!({ "claudeMaxProcesses": -1 })).is_err());
}

#[test]
fn a_segment_starts_with_the_workspaces_limits() {
    let w = cc();
    let script = || {
        vec![
            Do::Start("claude-ran"),
            Do::Step,
            Do::Text("Hi"),
            Do::EndStep,
            Do::Finish,
        ]
    };
    w.agent.script(script());
    w.send("one");
    assert_eq!(w.agent.requests()[0].limits, SegmentLimits::default());

    let slug = WorkspaceSlug::parse("dev").unwrap();
    let p = SettingsPatch {
        claude_max_memory_mb: Some(1024),
        ..patch(Some(15), Some(2), Some(1))
    };
    block_on(w.engine.set_settings(&slug, &p)).unwrap();
    w.agent.script(script());
    w.send("two");
    let limits = w.agent.requests()[1].limits;
    assert_eq!(limits, SegmentLimits::new(15, 2, 1, 1024));
    assert_eq!(limits.start_timeout, Duration::from_secs(15));
    assert_eq!(limits.idle_timeout, Duration::from_secs(120));
    assert_eq!(limits.max_processes, std::num::NonZeroUsize::new(1));
    assert_eq!(limits.max_memory, 1024 * 1024 * 1024);
}
