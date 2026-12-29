//! The core's command ports against real processes: a program run from its path with a clean
//! environment and the proxy's variables, the tree killed on a timeout, a host the level does
//! not let through coming back as its network entry, and `rtk` missing, of another version or
//! the pinned one. Windows-safe: the programs are the OS's own shell (and `curl` when there is
//! one).

// Test helpers panic on a broken setup: that is a failing test, as an unwrap in a #[test] is.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use papote_core::command::reach::NetworkJudge;
use papote_core::command::runner::{
    CommandError, CommandRequest, CommandRunner, CompactError, Compactor,
};
use papote_core::ids::WorkspaceSlug;
use papote_core::permission_items::{
    ApprovalLevel, Item, Preset, RiskSizes, Rule, SizeCondition, State,
};
use papote_core::plugin::activity::Activity;
use papote_server::commands::{ProcessCommands, RtkCompactor};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// The OS's shell, its folder, and the arguments that run `line` in it.
fn shell(line: &str) -> (PathBuf, Vec<String>) {
    if cfg!(windows) {
        let root = std::env::var("SystemRoot").unwrap_or_else(|_| r"C:\Windows".into());
        let cmd = Path::new(&root).join("System32").join("cmd.exe");
        (cmd, vec!["/d".into(), "/c".into(), line.into()])
    } else {
        (PathBuf::from("/bin/sh"), vec!["-c".into(), line.into()])
    }
}

/// The hosts of a run on *Ask every* with `allowed` as allow rows: any other host asks, so the
/// proxy refuses it for the run.
fn hosts(allowed: &[&str]) -> Arc<NetworkJudge> {
    let mut level = ApprovalLevel::preset(Preset::AskEvery);
    level.rules = allowed
        .iter()
        .map(|entry| Rule {
            item: Item::parse(&format!("network:{entry}")).unwrap(),
            size: SizeCondition::Any,
            state: State::Allow,
            once_a_turn: false,
        })
        .collect();
    Arc::new(NetworkJudge {
        level,
        always_deny: Vec::new(),
        sizes: RiskSizes::shipped(),
        lent: Vec::new(),
    })
}

fn request(path: PathBuf, args: Vec<String>, cwd: &Path) -> CommandRequest {
    CommandRequest {
        workspace: WorkspaceSlug::parse("dev").unwrap(),
        program: "sh".into(),
        program_dirs: vec![path.parent().unwrap().to_owned()],
        path,
        args,
        cwd: cwd.to_owned(),
        hosts: hosts(&[]),
        timeout: Duration::from_secs(30),
        max_output: 1024 * 1024,
    }
}

fn commands(app_data: &Path, proxy: Option<papote_proxy::ProxyHandle>) -> ProcessCommands {
    let seen: Arc<Mutex<Vec<Activity>>> = Arc::default();
    ProcessCommands::new(
        app_data,
        proxy,
        Arc::new(move |a| seen.lock().unwrap().push(a)),
    )
}

#[tokio::test]
async fn a_program_runs_with_a_clean_environment_and_the_proxy() {
    let app_data = tempfile::tempdir().unwrap();
    let cwd = tempfile::tempdir().unwrap();
    // Cargo sets it for this process: the run must not inherit it.
    assert!(std::env::var_os("CARGO_PKG_NAME").is_some());
    let proxy = papote_proxy::Proxy::start(Arc::new(|_| {})).await.unwrap();
    let ports = commands(app_data.path(), Some(proxy.handle()));
    let line = if cfg!(windows) { "set" } else { "env" };
    let (path, args) = shell(line);
    let done = ports.run(request(path, args, cwd.path())).await.unwrap();
    assert_eq!(done.exit_code, Some(0), "{done:?}");
    let env = done.stdout.to_ascii_uppercase();
    assert!(!env.contains("CARGO_PKG_NAME"), "{}", done.stdout);
    assert!(
        env.contains("HTTPS_PROXY=HTTP://PAPOTE:"),
        "{}",
        done.stdout
    );
    assert!(
        env.contains(".PAPOTE-RUNS"),
        "temp per run: {}",
        done.stdout
    );
    // The person's real home folders, as the server has them.
    for name in ["HOME", "USERPROFILE", "APPDATA", "LOCALAPPDATA"] {
        if let Some(value) = std::env::var(name).ok().filter(|v| !v.is_empty()) {
            let line = format!("{name}={value}").to_ascii_uppercase();
            assert!(env.contains(&line), "{line} missing: {}", done.stdout);
        }
    }
    // The run's credential is withdrawn and its folder removed once it ends.
    tokio::time::sleep(Duration::from_millis(300)).await;
    let runs = app_data.path().join(".papote-runs").join("papote");
    let left: Vec<_> = std::fs::read_dir(&runs)
        .map(|d| d.flatten().collect())
        .unwrap_or_default();
    assert!(left.is_empty(), "{left:?}");
}

/// The program `a_windows_program_gets_pathext_and_comspec` runs: it prints `PATHEXT`, `ComSpec`
/// and `PATH` as this process sees them, each line behind a prefix that tells it from libtest's
/// own output. Harmless when run by hand: it only prints.
#[cfg(windows)]
#[test]
#[ignore = "the program a_windows_program_gets_pathext_and_comspec runs, not a test of its own"]
fn print_the_windows_env() {
    for name in ["PATHEXT", "ComSpec", "PATH"] {
        let value = std::env::var_os(name).unwrap_or_default();
        println!("papote-env:[{}]", value.to_string_lossy());
    }
}

/// A command can start `.cmd` shims and `cmd.exe`: it has the server's `PATHEXT` and `ComSpec`
/// (or Windows' defaults). Read by this test binary itself (`print_the_windows_env`), which
/// invents nothing: PowerShell occasionally hung at startup on CI under load, and `cmd.exe`'s
/// own `set` would show its defaults for both.
#[cfg(windows)]
#[tokio::test]
async fn a_windows_program_gets_pathext_and_comspec() {
    let root = std::env::var("SystemRoot").unwrap_or_else(|_| r"C:\Windows".into());
    let program = std::env::current_exe().unwrap();
    let app_data = tempfile::tempdir().unwrap();
    let cwd = tempfile::tempdir().unwrap();
    let ports = commands(app_data.path(), None);
    let args = [
        "--ignored",
        "--exact",
        "command_process::print_the_windows_env",
        "--nocapture",
        "--test-threads=1",
    ]
    .into_iter()
    .map(String::from)
    .collect();
    let program_dir = program.parent().unwrap().to_owned();
    let done = ports.run(request(program, args, cwd.path())).await.unwrap();
    assert_eq!(done.exit_code, Some(0), "{done:?}");
    let lines: Vec<&str> = done
        .stdout
        .lines()
        // libtest's `test <name> ... ` precedes the first one on its line.
        .filter_map(|l| l.split_once("papote-env:").map(|(_, rest)| rest.trim()))
        .collect();
    assert_eq!(lines.len(), 3, "{done:?}");
    let own = |name: &str| std::env::var(name).ok().filter(|v| !v.is_empty());
    let pathext = own("PATHEXT").unwrap_or_else(|| ".COM;.EXE;.BAT;.CMD".into());
    let comspec = own("ComSpec").unwrap_or_else(|| format!(r"{root}\System32\cmd.exe"));
    assert_eq!(lines[0], format!("[{pathext}]"), "{done:?}");
    assert_eq!(lines[1], format!("[{comspec}]"), "{done:?}");
    // PATH stays the folders of the programs run, never the server's own.
    assert_eq!(lines[2], format!("[{}]", program_dir.display()), "{done:?}");
}

#[tokio::test]
async fn a_timeout_kills_the_tree_and_keeps_what_was_printed() {
    let app_data = tempfile::tempdir().unwrap();
    let cwd = tempfile::tempdir().unwrap();
    let ports = commands(app_data.path(), None);
    let line = if cfg!(windows) {
        "echo started & ping -n 30 127.0.0.1 >nul"
    } else {
        "echo started; sleep 30"
    };
    let (path, args) = shell(line);
    let mut req = request(path, args, cwd.path());
    req.timeout = Duration::from_secs(1);
    let began = Instant::now();
    let done = ports.run(req).await.unwrap();
    assert!(done.timed_out && done.exit_code.is_none(), "{done:?}");
    assert!(done.stdout.contains("started"));
    assert!(began.elapsed() < Duration::from_secs(20));
}

#[tokio::test]
async fn a_missing_program_or_folder_is_said_so() {
    let app_data = tempfile::tempdir().unwrap();
    let cwd = tempfile::tempdir().unwrap();
    let ports = commands(app_data.path(), None);
    let gone = cwd.path().join("no-such-program.exe");
    let err = ports
        .run(request(gone.clone(), vec![], cwd.path()))
        .await
        .unwrap_err();
    assert!(matches!(err, CommandError::ProgramMissing { .. }), "{err}");
    let (path, args) = shell("echo x");
    let err = ports
        .run(request(path, args, &cwd.path().join("nowhere")))
        .await
        .unwrap_err();
    assert!(matches!(err, CommandError::BadCwd(_)), "{err}");
}

/// `cargo` from `PATH` (rustup's proxy on most machines), as the person runs it.
fn cargo_on_path() -> Option<PathBuf> {
    let name = format!("cargo{}", std::env::consts::EXE_SUFFIX);
    std::env::split_paths(&std::env::var_os("PATH")?)
        .map(|d| d.join(&name))
        .find(|f| f.is_file())
}

#[tokio::test]
async fn rustups_cargo_runs_with_the_real_home_folders() {
    let Some(cargo) = cargo_on_path() else {
        eprintln!("no cargo on PATH: skipped");
        return;
    };
    // A run gets the real home folders, not this process's variables: rustup moved out of the
    // home folder by RUSTUP_HOME (the rust Docker images' /usr/local/rustup) is not found there.
    let home = std::env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" });
    if let (Some(set), Some(home)) = (std::env::var_os("RUSTUP_HOME"), home)
        && Path::new(&set) != Path::new(&home).join(".rustup")
    {
        eprintln!("RUSTUP_HOME is {set:?}, not the home folder's .rustup: skipped");
        return;
    }
    let app_data = tempfile::tempdir().unwrap();
    let cwd = tempfile::tempdir().unwrap();
    let ports = commands(app_data.path(), None);
    let mut req = request(cargo, vec!["--version".into()], cwd.path());
    req.program = "cargo".into();
    let done = ports.run(req).await.unwrap();
    assert_eq!(done.exit_code, Some(0), "{done:?}");
    assert!(done.stdout.starts_with("cargo "), "{done:?}");
}

/// `curl` from the OS when it has one (Windows 10 and later ship it).
fn curl() -> Option<PathBuf> {
    let candidates = if cfg!(windows) {
        let root = std::env::var("SystemRoot").unwrap_or_else(|_| r"C:\Windows".into());
        vec![Path::new(&root).join("System32").join("curl.exe")]
    } else {
        vec![PathBuf::from("/usr/bin/curl"), PathBuf::from("/bin/curl")]
    };
    candidates.into_iter().find(|p| p.is_file())
}

#[tokio::test]
async fn a_host_the_level_does_not_let_through_comes_back_as_its_entry() {
    let Some(curl) = curl() else {
        eprintln!("no curl on this machine: skipped");
        return;
    };
    let app_data = tempfile::tempdir().unwrap();
    let cwd = tempfile::tempdir().unwrap();
    let proxy = papote_proxy::Proxy::start(Arc::new(|_| {})).await.unwrap();
    let ports = commands(app_data.path(), Some(proxy.handle()));
    // Refused by the proxy before any connection: no network is needed.
    let args = vec![
        "-s".into(),
        "-o".into(),
        "-".into(),
        "--max-time".into(),
        "10".into(),
        "https://refused.example/".into(),
    ];
    let mut req = request(curl, args, cwd.path());
    req.hosts = hosts(&["https://crates.io"]);
    let done = ports.run(req).await.unwrap();
    assert_ne!(done.exit_code, Some(0), "{done:?}");
    assert_eq!(done.refused_hosts, ["https://refused.example"], "{done:?}");
}

/// The pinned `rtk` that `node tools/rtk/fetch.mjs debug` put in this build's output folder
/// (`target/debug`, above this test's `deps`), as the release puts it beside the server.
fn pinned_rtk() -> Option<PathBuf> {
    let exe = std::env::current_exe().ok()?;
    let rtk = exe
        .parent()?
        .parent()?
        .join(papote_server::commands::rtk_file_name());
    if rtk.is_file() {
        return Some(rtk);
    }
    eprintln!(
        "no rtk at {}: the present cases are skipped (node tools/rtk/fetch.mjs debug)",
        rtk.display()
    );
    None
}

#[tokio::test]
async fn a_missing_rtk_is_unavailable_and_a_present_one_compacts() {
    let app_data = tempfile::tempdir().unwrap();
    let missing = RtkCompactor::new(app_data.path().join("rtk.exe"), app_data.path());
    let err = missing
        .compact(
            "cargo-test",
            "a
",
        )
        .await
        .unwrap_err();
    assert!(matches!(err, CompactError::Unavailable(_)), "{err}");
    assert!(
        err.to_string()
            .starts_with("rtk unavailable (not found at ")
    );

    let Some(rtk) = pinned_rtk() else {
        return;
    };
    let real = RtkCompactor::new(rtk, app_data.path());
    real.check().await.unwrap();
    let raw = "running 2 tests
test a ... ok
test b ... FAILED

failures:

---- b stdout  ----
panicked

test result: FAILED. 1 passed; 1 failed
";
    let out = real.compact("cargo-test", raw).await.unwrap();
    assert!(out.contains("1 failed"), "{out}");
    assert!(!out.contains("test a ... ok"), "{out}");
    let unknown = real.compact("no-such-filter", raw).await.unwrap_err();
    assert!(matches!(unknown, CompactError::Failed(_)), "{unknown}");
}

#[tokio::test]
async fn an_rtk_of_another_version_is_unavailable_and_stays_so() {
    let Some(rtk) = pinned_rtk() else {
        return;
    };
    let app_data = tempfile::tempdir().unwrap();
    let wrong = RtkCompactor::expecting(rtk, app_data.path(), "0.0.1");
    let err = wrong
        .compact(
            "cargo-test",
            "a
",
        )
        .await
        .unwrap_err();
    assert!(matches!(err, CompactError::Unavailable(_)), "{err}");
    let said = err.to_string();
    assert!(
        said.ends_with(&format!(
            " is rtk {}, this Papote needs rtk 0.0.1)",
            papote_server::rtk::RTK_VERSION
        )),
        "{said}"
    );
    // Checked once: every later call answers the same, without running rtk again.
    let again = wrong
        .compact(
            "cargo-test",
            "a
",
        )
        .await
        .unwrap_err();
    assert_eq!(again.to_string(), said);
}

/// The id of a shell that ran and ended: no process has it now.
async fn dead_pid() -> u32 {
    let (path, args) = shell("exit 0");
    let spec = papote_process::Spec::new(path)
        .args(args)
        .stdin(papote_process::Io::Null)
        .stdout(papote_process::Io::Null)
        .stderr(papote_process::Io::Null);
    let mut child = papote_process::spawn(&spec).unwrap();
    let pid = child.id().unwrap();
    child.wait().await.unwrap();
    pid
}

#[tokio::test]
async fn starting_sweeps_the_folders_a_crashed_server_left_and_keeps_live_ones() {
    let app_data = tempfile::tempdir().unwrap();
    let runs = app_data.path().join(".papote-runs").join("papote");
    let stale = runs.join(format!("{}-4", dead_pid().await)).join("temp");
    // A folder of this process: a run under way, as another live server's would be.
    let live = runs
        .join(format!("{}-999", std::process::id()))
        .join("temp");
    for folder in [&stale, &live] {
        std::fs::create_dir_all(folder).unwrap();
        std::fs::write(folder.join("left.txt"), b"x").unwrap();
    }
    let _ports = commands(app_data.path(), None);
    let stale_run = stale.parent().unwrap();
    let began = Instant::now();
    while stale_run.exists() && began.elapsed() < Duration::from_secs(10) {
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    assert!(!stale_run.exists(), "the crashed server's folder stayed");
    assert!(
        live.join("left.txt").exists(),
        "a live run's folder was removed"
    );
}
