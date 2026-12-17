//! [`Runs::stop_under`] against real programs: the runs inside a conversation's working folder
//! stop, those beside it go on, and a stop that outlasts its bound is reported live.
#![allow(clippy::unwrap_used, clippy::expect_used)] // a failing unwrap is a failing test

use crate::{Limits, NewRun, Owner, RunInfo, RunState, Runs, StoppedBy, resolve_cwd};
use papote_core::fakes::{CountingIds, FakeClock};
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

fn table() -> Runs {
    Runs::new(
        Arc::new(CountingIds::default()),
        Arc::new(FakeClock::default()),
    )
}

/// A run of `name` that keeps going for about 30 seconds, in `cwd` of `workspace`.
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

fn state_of(runs: &Runs, script: &str) -> RunInfo {
    runs.list()
        .into_iter()
        .rev()
        .find(|i| i.script == script)
        .unwrap()
}

#[tokio::test]
async fn the_runs_inside_the_folder_stop_and_those_beside_it_go_on() {
    let ws = tempfile::tempdir().unwrap();
    for dir in [".papote/work/ab/web", ".papote/work/abc"] {
        std::fs::create_dir_all(ws.path().join(dir)).unwrap();
    }
    let runs = table();
    let limits = Limits::default();
    for (name, cwd) in [
        ("inside", Some(".papote/work/ab")),
        ("deep", Some(".papote/work/ab/web")),
        ("root", None),
        ("sibling", Some(".papote/work/abc")),
    ] {
        runs.start(long(name, ws.path(), cwd), limits)
            .await
            .unwrap();
    }
    let folder = resolve_cwd(ws.path(), Some(".papote/work/ab")).unwrap();
    let stopped = runs
        .stop_under(&folder, StoppedBy::WorktreeEnd, Duration::from_secs(15))
        .await;
    let mut names: Vec<&str> = stopped.iter().map(|i| i.script.as_str()).collect();
    names.sort_unstable();
    assert_eq!(names, ["deep", "inside"]);
    for info in &stopped {
        assert_eq!(info.state, RunState::Stopped, "{info:?}");
        assert_eq!(info.stopped_by, Some(StoppedBy::WorktreeEnd));
    }
    for name in ["root", "sibling"] {
        let info = state_of(&runs, name);
        assert_eq!(info.state, RunState::Running, "{name}");
        assert_eq!(info.stopped_by, None);
    }
    // Stopped runs stay readable; the plugin's own Stop leaves no cause.
    assert_eq!(runs.list().len(), 4);
    let root = runs.live_of("root").unwrap();
    assert_eq!(root.stop().await.stopped_by, None);
    runs.stop_all().await;
}

#[tokio::test]
async fn a_stop_past_its_bound_is_reported_live_and_goes_on() {
    let ws = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(ws.path().join(".papote/work/a")).unwrap();
    let runs = table();
    let run = runs
        .start(
            long("dev", ws.path(), Some(".papote/work/a")),
            Limits::default(),
        )
        .await
        .unwrap();
    let folder = resolve_cwd(ws.path(), Some(".papote/work/a")).unwrap();
    let got = runs
        .stop_under(&folder, StoppedBy::WorktreeEnd, Duration::ZERO)
        .await;
    assert_eq!(got.len(), 1);
    assert!(got[0].state.is_live(), "{:?}", got[0]);
    assert_eq!(got[0].stopped_by, Some(StoppedBy::WorktreeEnd));
    let info = tokio::time::timeout(Duration::from_secs(15), run.ended())
        .await
        .expect("the stop went on");
    assert_eq!(info.state, RunState::Stopped);
    assert_eq!(info.stopped_by, Some(StoppedBy::WorktreeEnd));
}
