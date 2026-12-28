//! The table against real programs: the platform shell (`cmd` on Windows, `sh` elsewhere).
#![allow(clippy::unwrap_used, clippy::expect_used)] // a failing unwrap is a failing test

use crate::{Limits, NewRun, Owner, RunError, RunInfo, RunState, Runs, Stream};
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

/// A run of the platform shell with `script` (`cmd /d /s /c` or `sh -c`) in `workspace`.
fn shell(name: &str, workspace: &Path, windows: &str, unix: &str) -> NewRun {
    let (program, args) = if cfg!(windows) {
        ("cmd", vec!["/d", "/s", "/c", windows])
    } else {
        ("sh", vec!["-c", unix])
    };
    NewRun {
        script: name.into(),
        program: program.into(),
        args: args.into_iter().map(String::from).collect(),
        cwd: None,
        env: Vec::new(),
        owner: Owner::Person,
        workspace: workspace.to_owned(),
    }
}

/// A run that keeps going for about 30 seconds.
fn long(name: &str, workspace: &Path) -> NewRun {
    shell(name, workspace, "ping -n 30 127.0.0.1 >nul", "sleep 30")
}

async fn ended(run: &crate::Run) -> RunInfo {
    tokio::time::timeout(Duration::from_secs(30), run.ended())
        .await
        .expect("the run ends")
}

/// The whole log, with each chunk's stream.
fn log(run: &crate::Run) -> Vec<(Stream, String)> {
    run.read(0, usize::MAX)
        .chunks
        .into_iter()
        .map(|c| (c.stream, c.text))
        .collect()
}

fn text_of(log: &[(Stream, String)], stream: Stream) -> String {
    log.iter()
        .filter(|(s, _)| *s == stream)
        .map(|(_, t)| t.as_str())
        .collect()
}

#[tokio::test]
async fn a_run_reads_both_pipes_and_ends_with_its_exit_code() {
    let ws = tempfile::tempdir().unwrap();
    let runs = table();
    let new = shell(
        "fails",
        ws.path(),
        "echo out & echo err 1>&2 & exit /b 3",
        "echo out; echo err >&2; exit 3",
    );
    let run = runs.start(new, Limits::default()).await.unwrap();
    assert!(run.info().pid.is_some());
    let info = ended(&run).await;
    assert_eq!((info.state, info.exit_code), (RunState::Failed, Some(3)));
    assert!(info.ended_at.is_some());
    let log = log(&run);
    assert_eq!(text_of(&log, Stream::Stdout).trim(), "out");
    assert_eq!(text_of(&log, Stream::Stderr).trim(), "err");
    let first = &log.first().unwrap().1;
    assert_eq!(log.first().unwrap().0, Stream::System);
    assert!(
        first.contains(if cfg!(windows) { "cmd.exe" } else { "sh" }),
        "{first}"
    );
    assert_eq!(
        log.last().unwrap(),
        &(
            Stream::System,
            "The script failed with exit code 3.\n".into()
        )
    );
    assert_eq!(info.log_bytes, run.read(0, usize::MAX).cursor);
}

#[tokio::test]
async fn a_reader_resumes_from_its_cursor_while_the_run_writes() {
    let ws = tempfile::tempdir().unwrap();
    let runs = table();
    let new = shell(
        "ok",
        ws.path(),
        "echo one & ping -n 2 127.0.0.1 >nul & echo two",
        "echo one; sleep 1; echo two",
    );
    let run = runs.start(new, Limits::default()).await.unwrap();
    let mut cursor = 0;
    let mut seen = String::new();
    while run.info().state.is_live() || cursor < run.info().log_bytes {
        let read = run.read(cursor, 7);
        assert_eq!(read.dropped, 0);
        seen.extend(read.chunks.iter().map(|c| c.text.as_str()));
        cursor = read.cursor;
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    let info = ended(&run).await;
    assert_eq!(info.state, RunState::Succeeded);
    let whole: String = log(&run).into_iter().map(|(_, t)| t).collect();
    assert_eq!(seen, whole, "small reads put together are the whole log");
    assert!(whole.contains("one") && whole.contains("two"));
}

#[tokio::test]
async fn the_persons_environment_reaches_the_run_with_ours_and_the_scripts() {
    let ws = tempfile::tempdir().unwrap();
    let runs = table();
    let mut new = shell(
        "env",
        ws.path(),
        "echo %PAPOTE_RUN% %FORCE_COLOR% %MY_VAR%",
        "echo $PAPOTE_RUN $FORCE_COLOR $MY_VAR",
    );
    new.env = vec![("MY_VAR".into(), "hello".into())];
    let run = runs.start(new, Limits::default()).await.unwrap();
    ended(&run).await;
    let out = text_of(&log(&run), Stream::Stdout);
    assert_eq!(out.trim(), format!("{} 1 hello", run.id()));
}

/// A run whose grandchild writes `marker.txt` in `workspace` after about 3 seconds, while
/// the first process waits 30.
fn tree(workspace: &Path) -> NewRun {
    if cfg!(windows) {
        std::fs::write(
            workspace.join("later.bat"),
            "@ping -n 4 127.0.0.1 >nul\r\n@echo done> marker.txt\r\n",
        )
        .unwrap();
        shell(
            "tree",
            workspace,
            r"start /b cmd /d /c .\later.bat & ping -n 30 127.0.0.1 >nul",
            "",
        )
    } else {
        shell(
            "tree",
            workspace,
            "",
            "(sleep 3; touch marker.txt) & sleep 30",
        )
    }
}

#[tokio::test]
async fn the_trees_grandchild_writes_its_marker_when_left_alone() {
    let ws = tempfile::tempdir().unwrap();
    let runs = table();
    let run = runs
        .start(tree(ws.path()), Limits::default())
        .await
        .unwrap();
    tokio::time::sleep(Duration::from_secs(6)).await;
    assert!(ws.path().join("marker.txt").exists(), "{:?}", log(&run));
    run.stop().await;
}

#[tokio::test]
async fn stop_ends_the_whole_tree() {
    let ws = tempfile::tempdir().unwrap();
    let marker = ws.path().join("marker.txt");
    let runs = table();
    let run = runs
        .start(tree(ws.path()), Limits::default())
        .await
        .unwrap();
    tokio::time::sleep(Duration::from_millis(800)).await;
    let id = run.id();
    let stopping = runs.stop(&id);
    let info = tokio::time::timeout(Duration::from_secs(15), stopping)
        .await
        .expect("the stop returns")
        .unwrap();
    assert_eq!(info.state, RunState::Stopped);
    assert_eq!(
        log(&run).last().unwrap(),
        &(Stream::System, "The script was stopped.\n".into())
    );
    tokio::time::sleep(Duration::from_secs(5)).await;
    assert!(!marker.exists(), "the grandchild was ended with the tree");
}

#[tokio::test]
async fn a_live_script_cannot_start_twice_and_the_limit_holds() {
    let ws = tempfile::tempdir().unwrap();
    let runs = table();
    let limits = Limits {
        max_runs: 1,
        ..Limits::default()
    };
    let first = runs.start(long("dev", ws.path()), limits).await.unwrap();
    let again = runs.start(long("DEV", ws.path()), limits).await;
    match again {
        Err(RunError::AlreadyRunning { run, .. }) => assert_eq!(run, first.id()),
        other => panic!("{:?}", other.map(|r| r.info())),
    }
    let other = runs.start(long("test", ws.path()), limits).await;
    assert!(matches!(other, Err(RunError::Limit { max: 1 })));
    assert!(runs.live_of("Dev").is_some());

    let second = runs.restart(long("dev", ws.path()), limits).await.unwrap();
    assert_ne!(second.id(), first.id());
    assert_eq!(first.info().state, RunState::Stopped);
    assert_eq!(runs.list().len(), 2, "the stopped run stays readable");
    assert!(matches!(runs.forget(&second.id()), Err(RunError::Live(_))));
    runs.forget(&first.id()).unwrap();
    assert!(matches!(runs.get(&first.id()), Err(RunError::NotFound(_))));

    runs.stop_all().await;
    assert_eq!(second.info().state, RunState::Stopped);
    assert!(runs.list().is_empty());
}

#[tokio::test]
async fn a_start_that_cannot_happen_says_why_and_starts_nothing() {
    let ws = tempfile::tempdir().unwrap();
    let runs = table();
    let mut outside = shell("x", ws.path(), "echo", "echo");
    outside.cwd = Some("..".into());
    let err = runs.start(outside, Limits::default()).await.err().unwrap();
    assert_eq!(err.to_string(), "the folder .. is outside the workspace");

    let mut missing = shell("x", ws.path(), "echo", "echo");
    missing.cwd = Some("web".into());
    let err = runs.start(missing, Limits::default()).await.err().unwrap();
    assert_eq!(err.to_string(), "the folder web does not exist");

    let mut absent = shell("x", ws.path(), "echo", "echo");
    absent.program = "papote-no-such-program".into();
    let err = runs.start(absent, Limits::default()).await.err().unwrap();
    assert_eq!(
        err.to_string(),
        "papote-no-such-program was not found on your PATH"
    );

    let mut bad_env = shell("x", ws.path(), "echo", "echo");
    bad_env.env = vec![("PAPOTE_TOKEN".into(), "x".into())];
    let err = runs.start(bad_env, Limits::default()).await.err().unwrap();
    assert!(matches!(err, RunError::BadEnv { .. }), "{err}");
    assert!(runs.list().is_empty());
}

#[cfg(windows)]
#[tokio::test]
async fn a_cmd_launcher_starts_with_plain_arguments_only() {
    let ws = tempfile::tempdir().unwrap();
    std::fs::write(ws.path().join("say.cmd"), "@echo said %*\r\n").unwrap();
    let runs = table();
    let mut plain = shell("say", ws.path(), "", "");
    plain.program = "./say".into();
    plain.args = vec!["--filter=web".into(), "dev".into()];
    let run = runs.start(plain.clone(), Limits::default()).await.unwrap();
    assert_eq!(ended(&run).await.state, RunState::Succeeded);
    // The standard library quotes an argument holding `=` for cmd.exe; `%*` hands it on
    // quoted, and the program the launcher starts (node) reads it whole.
    assert_eq!(
        text_of(&log(&run), Stream::Stdout).trim(),
        "said \"--filter=web\" dev"
    );

    plain.args = vec!["a&b".into()];
    let err = runs.start(plain, Limits::default()).await.err().unwrap();
    assert!(matches!(
        err,
        RunError::Process(papote_process::ProcessError::BatchArgument { .. })
    ));
    assert!(err.to_string().contains("say.cmd is a batch file"), "{err}");
}

/// `npm` is `npm.cmd` beside an extensionless `sh` script: found by the run's `PATHEXT` and
/// started through `cmd.exe`. Skipped, with a note, on a machine without Node.
#[cfg(windows)]
#[tokio::test]
async fn npm_version_runs_on_windows() {
    if papote_process::which::find_in_path(
        "npm",
        std::env::var_os("PATH").as_deref(),
        &[".cmd".into()],
    )
    .is_none()
    {
        eprintln!("npm is not on this machine's PATH: skipped");
        return;
    }
    let ws = tempfile::tempdir().unwrap();
    let runs = table();
    let mut npm = shell("npm", ws.path(), "", "");
    npm.program = "npm".into();
    npm.args = vec!["--version".into()];
    let run = runs.start(npm, Limits::default()).await.unwrap();
    let info = tokio::time::timeout(Duration::from_secs(60), run.ended())
        .await
        .expect("npm ends");
    let log = log(&run);
    assert_eq!(info.state, RunState::Succeeded, "{log:?}");
    assert!(log[0].1.to_ascii_lowercase().contains("npm.cmd"), "{log:?}");
    let version = text_of(&log, Stream::Stdout);
    assert!(
        version.trim().split('.').all(|p| p.parse::<u32>().is_ok()),
        "{version:?}"
    );
}
