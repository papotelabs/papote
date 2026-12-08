//! Windows batch-file launchers (`pnpm.cmd`, `npm.cmd`) started with piped output through the
//! standard spawn, under [`Spec::require_plain_batch_args`] (wiki: Runner plugin, Decisions 5).
//! Each test is Windows only: elsewhere there are no batch files.
#![cfg(windows)]
#![allow(clippy::unwrap_used, clippy::expect_used)] // a failing unwrap is a failing test

use papote_process::{Io, ProcessError, Spec, Supervised, spawn};
use std::path::{Path, PathBuf};
use std::time::Duration;
use tokio::io::AsyncReadExt;

/// Writes `body` as the batch file `name` in `dir`.
fn launcher(dir: &Path, name: &str, body: &str) -> PathBuf {
    let path = dir.join(name);
    std::fs::write(&path, body).unwrap();
    path
}

fn piped(spec: Spec) -> Spec {
    spec.stdout(Io::Piped)
        .stderr(Io::Piped)
        .require_plain_batch_args()
}

/// Reads both pipes to the end, at once (a full pipe would block the child), and waits for it.
async fn finish(child: &mut Supervised) -> (String, String, Option<i32>) {
    let mut out = child.take_stdout().expect("stdout piped");
    let mut err = child.take_stderr().expect("stderr piped");
    let (mut o, mut e) = (Vec::new(), Vec::new());
    let read = async {
        let (a, b) = tokio::join!(out.read_to_end(&mut o), err.read_to_end(&mut e));
        a.unwrap();
        b.unwrap();
    };
    tokio::time::timeout(Duration::from_secs(60), read)
        .await
        .expect("output ends");
    let status = child.wait().await.unwrap();
    (
        String::from_utf8_lossy(&o).into_owned(),
        String::from_utf8_lossy(&e).into_owned(),
        status.code(),
    )
}

/// Where a `PATHEXT` search of `PATH` finds `name`, as the shell does on Windows: in each folder,
/// the extensions in order and never the bare name (npm installs an extensionless `sh` script
/// beside each `.cmd`, which `CreateProcessW` cannot run). Only `.exe` and `.cmd` are tried, as
/// a caller starting programs should: `PATHEXT` also lists `.js` and `.vbs`.
fn find(name: &str) -> Option<PathBuf> {
    let path = std::env::var_os("PATH")?;
    std::env::split_paths(&path)
        .filter(|d| d.is_absolute())
        .find_map(|d| {
            [".exe", ".cmd"]
                .iter()
                .map(|ext| d.join(format!("{name}{ext}")))
                .find(|p| p.is_file())
        })
}

#[tokio::test]
async fn a_launcher_gets_plain_arguments_and_its_output_through_the_pipes() {
    let dir = tempfile::tempdir().unwrap();
    let script = launcher(
        dir.path(),
        "tool.CMD",
        "@echo off\r\necho ARGS=%*\r\necho warn 1>&2\r\nexit /b 3\r\n",
    );
    let spec = piped(Spec::new(&script).args([
        "run",
        "--filter=web",
        r"C:\work\a b\x.ts",
        "pkg@1.2.3",
        "a,b+c",
    ]));
    let mut child = spawn(&spec).unwrap();
    let (out, err, code) = finish(&mut child).await;
    // The standard library quotes what holds a space, `=` or `,`; `%*` hands the line on whole.
    assert_eq!(
        out.trim_end(),
        r#"ARGS=run "--filter=web" "C:\work\a b\x.ts" pkg@1.2.3 "a,b+c""#
    );
    assert_eq!(err.trim_end(), "warn");
    assert_eq!(code, Some(3), "the launcher's exit code is the run's");
}

#[tokio::test]
async fn a_launcher_runs_with_no_lookup_in_the_current_folder() {
    let dir = tempfile::tempdir().unwrap();
    let script = launcher(
        dir.path(),
        "env.cmd",
        "@echo off\r\necho NO_CWD=%NoDefaultCurrentDirectoryInExePath%\r\n",
    );
    let mut child = spawn(&piped(Spec::new(&script).env_clear())).unwrap();
    let (out, _, code) = finish(&mut child).await;
    assert_eq!(out.trim_end(), "NO_CWD=1");
    assert_eq!(code, Some(0));
}

#[tokio::test]
async fn an_argument_cmd_would_read_refuses_the_start_and_nothing_runs() {
    let dir = tempfile::tempdir().unwrap();
    let ran = dir.path().join("ran.txt");
    let script = launcher(
        dir.path(),
        "tool.cmd",
        &format!("@echo %* > \"{}\"\r\n", ran.display()),
    );
    for bad in ["&", "|", "^", "%", "\"", "<", ">", "\n"] {
        let arg = format!("x{bad}echo injected");
        let error = spawn(&piped(Spec::new(&script).args(["ok", &arg]))).expect_err("refused");
        let expected = bad.chars().next().unwrap();
        assert!(
            matches!(&error, ProcessError::BatchArgument { program, arg: a, character }
                if program == "tool.cmd" && *a == arg && *character == expected),
            "{bad:?}: {error}"
        );
    }
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert!(!ran.exists(), "the launcher never ran");
}

#[tokio::test]
async fn a_program_that_is_not_a_batch_file_keeps_any_argument() {
    // `where /Q` looks for the pattern and prints nothing: what matters is that it started.
    let spec = piped(Spec::new("where.exe").args(["/Q", "nothing&here|at%all%"]));
    let mut child = spawn(&spec).unwrap();
    let (_, _, code) = finish(&mut child).await;
    assert_eq!(code, Some(1), "not found, but run");
}

#[tokio::test]
async fn killing_a_launcher_ends_what_it_started() {
    let dir = tempfile::tempdir().unwrap();
    // cmd.exe runs the launcher, which runs ping: three processes in the one Job object.
    let script = launcher(
        dir.path(),
        "slow.cmd",
        "@echo started\r\n@ping -n 60 127.0.0.1 >nul\r\n",
    );
    let mut child = spawn(&piped(Spec::new(&script))).unwrap();
    let mut out = child.take_stdout().unwrap();
    let mut first = [0u8; 7];
    tokio::time::timeout(Duration::from_secs(10), out.read_exact(&mut first))
        .await
        .expect("started")
        .unwrap();
    assert_eq!(&first, b"started");
    child.kill().await.unwrap();
    // ping holds a copy of stdout: end of file only once it is dead too.
    let mut rest = Vec::new();
    tokio::time::timeout(Duration::from_secs(10), out.read_to_end(&mut rest))
        .await
        .expect("end of file once the tree is gone")
        .unwrap();
}

/// A bare name is looked up by the standard library as `<name>.exe` only: `npm` alone is not
/// found, so a caller must find `npm.cmd` itself.
#[tokio::test]
async fn a_bare_launcher_name_is_not_found_without_a_pathext_search() {
    if find("npm").is_none_or(|p| p.extension().is_some_and(|e| e == "exe")) {
        eprintln!("skipped: npm.cmd is not on this machine's PATH");
        return;
    }
    let error = spawn(&piped(Spec::new("npm").arg("--version"))).expect_err("not found");
    assert!(
        matches!(&error, ProcessError::Spawn { source, .. } if source.kind() == std::io::ErrorKind::NotFound),
        "{error}"
    );
}

/// The real launchers of this machine, when installed: `pnpm --version` and `npm --version`,
/// their output read through the pipes. Each is skipped, saying so, when it is missing.
#[tokio::test]
async fn the_real_pnpm_and_npm_print_their_version_through_the_pipes() {
    for name in ["pnpm", "npm", "yarn"] {
        let Some(program) = find(name) else {
            eprintln!("skipped: {name} is not on this machine's PATH");
            continue;
        };
        let mut child = spawn(&piped(Spec::new(&program).arg("--version"))).unwrap();
        let (out, err, code) = finish(&mut child).await;
        assert_eq!(code, Some(0), "{name} at {}: {err}", program.display());
        let version = out.trim();
        let parts: Vec<&str> = version.split('.').collect();
        assert!(
            parts.len() == 3 && parts.iter().all(|p| p.parse::<u32>().is_ok()),
            "{name} printed {out:?}"
        );
        eprintln!("{name} ({}) printed {version}", program.display());
    }
}
