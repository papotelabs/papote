//! [`RunTables::stop_under`]: the live runs of one workspace whose folder lies inside a working
//! folder are stopped, whichever plugin's table holds them; the rest go on.
#![allow(clippy::unwrap_used)] // a failing unwrap is a failing test

use super::RunTables;
use papote_core::fakes::{CountingIds, FakeClock};
use papote_core::ids::WorkspaceSlug;
use papote_core::plugin::names::PluginId;
use papote_runs::{Limits, NewRun, Owner, RunState, StoppedBy, resolve_cwd};
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

fn long(name: &str, workspace: &Path, cwd: Option<&str>) -> NewRun {
    let (program, args) = if cfg!(windows) {
        ("cmd", vec!["/d", "/s", "/c", "ping -n 30 127.0.0.1 >nul"])
    } else {
        ("sh", vec!["-c", "sleep 30"])
    };
    NewRun {
        script: name.into(),
        program: program.into(),
        args: args.into_iter().map(String::from).collect(),
        cwd: cwd.map(str::to_owned),
        env: Vec::new(),
        owner: Owner::Person,
        workspace: workspace.to_owned(),
    }
}

#[tokio::test]
async fn the_runs_inside_the_folder_stop_in_every_plugins_table_of_the_workspace_only() {
    let ws = tempfile::tempdir().unwrap();
    for dir in [".papote/work/ab/web", ".papote/work/abc"] {
        std::fs::create_dir_all(ws.path().join(dir)).unwrap();
    }
    let tables = RunTables::new(
        Arc::new(CountingIds::default()),
        Arc::new(FakeClock::default()),
    );
    let (dev, other_ws) = (
        WorkspaceSlug::parse("dev").unwrap(),
        WorkspaceSlug::parse("else").unwrap(),
    );
    let (runner, other) = (
        PluginId::parse("runner").unwrap(),
        PluginId::parse("other").unwrap(),
    );
    let limits = Limits::default();
    for (slug, plugin, name, cwd) in [
        (&dev, &runner, "inside", Some(".papote/work/ab")),
        (&dev, &runner, "root", None),
        (&dev, &runner, "sibling", Some(".papote/work/abc")),
        (&dev, &other, "deep", Some(".papote/work/ab/web")),
        (&other_ws, &runner, "elsewhere", Some(".papote/work/ab")),
    ] {
        let runs = tables.runs(slug, plugin);
        runs.start(long(name, ws.path(), cwd), limits)
            .await
            .unwrap();
    }
    let folder = resolve_cwd(ws.path(), Some(".papote/work/ab")).unwrap();
    let done = tables
        .stop_under(&dev, &folder, Duration::from_secs(15))
        .await;
    assert!(done.still_live.is_empty(), "{done:?}");
    let mut got: Vec<(String, String)> = done
        .stopped
        .iter()
        .map(|r| (r.plugin.to_string(), r.script.clone()))
        .collect();
    got.sort();
    assert_eq!(
        got,
        [
            ("other".to_owned(), "deep".to_owned()),
            ("runner".to_owned(), "inside".to_owned())
        ]
    );
    for (slug, plugin, name, stopped) in [
        (&dev, &runner, "inside", true),
        (&dev, &runner, "root", false),
        (&dev, &runner, "sibling", false),
        (&dev, &other, "deep", true),
        (&other_ws, &runner, "elsewhere", false),
    ] {
        let info = tables
            .runs(slug, plugin)
            .list()
            .into_iter()
            .find(|i| i.script == name)
            .unwrap();
        if stopped {
            assert_eq!(info.state, RunState::Stopped, "{name}");
            assert_eq!(info.stopped_by, Some(StoppedBy::WorktreeEnd), "{name}");
        } else {
            assert_eq!(info.state, RunState::Running, "{name}");
        }
    }
    tables.end_all().await;
}
