// A broken test setup panics: that is a failing test.
#![allow(clippy::unwrap_used)]

use super::*;
use crate::broker::tests::broker;
use crate::state::Captured;
use papote_core::plugin::sandbox::{GrantedProgram, Preopen, ProxyAccess};

/// The platform shell under a granted name, and the arguments that print its environment
/// and whether its home folder exists.
pub(super) fn shell() -> (GrantedProgram, Vec<String>) {
    if cfg!(windows) {
        let root = std::env::var("SystemRoot").unwrap_or_else(|_| r"C:\Windows".into());
        let program = GrantedProgram::new(
            "cmd",
            Some(PathBuf::from(format!(r"{root}\System32\cmd.exe"))),
        );
        // Separate words, none quoted: the home folder (under the temporary folder) has no space.
        let script = [
            "/D",
            "/C",
            "set",
            "&",
            "if",
            "exist",
            r"%HOME%\",
            "echo",
            "HOME-EXISTS",
        ];
        (program, script.map(String::from).to_vec())
    } else {
        let program = GrantedProgram::new("sh", Some(PathBuf::from("/bin/sh")));
        let script = r#"env; test -d "$HOME" && echo HOME-EXISTS"#;
        (program, vec!["-c".into(), script.into()])
    }
}

pub(super) struct Lab {
    pub _dir: tempfile::TempDir,
    pub broker: Arc<Broker>,
    pub captured: Captured,
    pub data: PathBuf,
    pub cache: PathBuf,
}

pub(super) fn lab() -> Lab {
    let dir = tempfile::tempdir().unwrap();
    let (data, cache, ws) = (
        dir.path().join("data"),
        dir.path().join("cache"),
        dir.path().join("ws"),
    );
    for d in [&data, &cache, &ws] {
        std::fs::create_dir_all(d).unwrap();
    }
    let preopen = |host: &Path, guest: &str, access| Preopen {
        host: host.to_owned(),
        guest: guest.into(),
        access,
    };
    let (b, captured) = broker(vec![
        preopen(&ws, "/workspace", Access::Read),
        preopen(&cache, "/cache", Access::ReadWrite),
        preopen(&data, "/data", Access::ReadWrite),
    ]);
    let mut b = Arc::into_inner(b).unwrap();
    b.own_data = data.clone();
    b.own_cache = cache.clone();
    b.set_programs(vec![shell().0, GrantedProgram::new("gone", None)]);
    b.proxy = Some(ProxyAccess {
        address: "127.0.0.1:9".into(),
        credential: "c0ffee".into(),
    });
    Lab {
        _dir: dir,
        broker: Arc::new(b),
        captured,
        data,
        cache,
    }
}

pub(super) fn request(program: &str, args: Vec<String>) -> Request {
    Request {
        program: program.into(),
        args,
        cwd: Some("/workspace".into()),
        env: vec![("TOOL_CACHE".into(), "/cache/tool".into())],
        timeout_ms: Some(20_000),
    }
}

#[tokio::test]
async fn a_granted_program_runs_in_a_clean_environment() {
    let lab = lab();
    let (program, args) = shell();
    let mut command = request(&program.name, args);
    // A literal value, with a space and an `=`, is passed as is.
    command
        .env
        .push(("GREETING".into(), "hello world=1".into()));
    let out = run(&lab.broker, command, None).await.unwrap();
    assert_eq!(
        out.exit_code,
        Some(0),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let text = String::from_utf8_lossy(&out.stdout).into_owned();
    assert!(
        text.contains("HOME-EXISTS"),
        "the run's home exists: {text}"
    );
    let vars: Vec<(String, String)> = text
        .lines()
        .filter_map(|l| l.split_once('='))
        .map(|(k, v)| (k.to_ascii_uppercase(), v.to_owned()))
        .collect();
    let get = |k: &str| vars.iter().find(|(n, _)| n == k).map(|(_, v)| v.clone());
    let folder = get("PATH").unwrap();
    assert_eq!(
        PathBuf::from(&folder),
        program.path.unwrap().parent().unwrap()
    );
    let home = PathBuf::from(get("HOME").unwrap());
    assert!(home.starts_with(lab.data.join(RUNS_FOLDER)), "{home:?}");
    assert_eq!(get("USERPROFILE"), get("HOME"));
    assert!(PathBuf::from(get("TEMP").unwrap()).starts_with(&lab.data));
    assert_eq!(
        get("HTTPS_PROXY").as_deref(),
        Some("http://papote:c0ffee@127.0.0.1:9")
    );
    assert_eq!(
        get("ALL_PROXY").as_deref(),
        Some("socks5h://papote:c0ffee@127.0.0.1:9")
    );
    assert_eq!(
        get("TOOL_CACHE").map(PathBuf::from),
        Some(lab.cache.join("tool"))
    );
    assert_eq!(get("GREETING").as_deref(), Some("hello world=1"));
    // Nothing of the runner's own environment: only what the clean environment sets, and
    // what the shell itself adds.
    let allowed = [
        "PATH",
        "HOME",
        "USERPROFILE",
        "TEMP",
        "TMP",
        "TMPDIR",
        "SYSTEMROOT",
        "SYSTEMDRIVE",
        "WINDIR", // kept by `Spec::env_clear` on Windows
        "HTTPS_PROXY",
        "HTTP_PROXY",
        "ALL_PROXY",
        "TOOL_CACHE",
        "GREETING", // set by the runner
        "PROMPT",
        "COMSPEC",
        "PATHEXT",
        "PWD",
        "SHLVL",
        "_",
        "OLDPWD", // set by the shell
    ];
    let unexpected: Vec<&String> = vars
        .iter()
        .map(|(k, _)| k)
        .filter(|k| !allowed.contains(&k.as_str()))
        .collect();
    assert!(unexpected.is_empty(), "inherited: {unexpected:?}");
    // The run's folders are gone.
    let runs = std::fs::read_dir(lab.data.join(RUNS_FOLDER))
        .unwrap()
        .count();
    assert_eq!(runs, 0);
    // Reported when it started and when it ended.
    let lines = lab.captured.lines();
    assert_eq!(lines.len(), 2, "{lines:?}");
    for line in &lines {
        assert!(line.contains(r#""interface":"process""#), "{line}");
        assert!(line.contains(r#""outcome":"allowed""#), "{line}");
        assert!(!line.contains("c0ffee"), "no credential in a report");
        assert!(!line.contains("hello world"), "no value in a report");
    }
    assert!(lines[0].contains("started"), "{}", lines[0]);
    assert!(lines[1].contains("exit 0"), "{}", lines[1]);
}

/// What a refused request must end with.
type Expected = fn(&RunError) -> bool;

#[tokio::test]
async fn refusals_are_reported_and_nothing_runs() {
    let lab = lab();
    let name = shell().0.name;
    let env = |key: &str, value: &str| Request {
        env: vec![(key.into(), value.into())],
        ..request(&name, vec![])
    };
    let refused_env: Expected = |e| matches!(e, RunError::EnvRefused(_));
    let host_folder = if cfg!(windows) { r"C:\Windows" } else { "/etc" };
    let cases: Vec<(Request, Expected)> = vec![
        (request("curl", vec![]), |e| {
            matches!(e, RunError::NotGranted(_))
        }),
        (request("gone", vec![]), |e| {
            matches!(e, RunError::ProgramMissing(_))
        }),
        (
            Request {
                cwd: Some("/workspace/../..".into()),
                ..request(&name, vec![])
            },
            |e| matches!(e, RunError::CwdRefused(_)),
        ),
        // Names Papote sets or denies, whatever the value.
        (env("PATH", "/cache"), refused_env),
        (env("Path", "x"), refused_env),
        (env("https_proxy", "http://elsewhere:1"), refused_env),
        (env("NO_PROXY", "*"), refused_env),
        (env("LD_PRELOAD", "x.so"), refused_env),
        (env("DYLD_INSERT_LIBRARIES", "x"), refused_env),
        (env("SystemRoot", "x"), refused_env),
        (env("TMP", "/cache"), refused_env),
        (env("PAPOTE_PLUGIN", "other"), refused_env),
        // A path is a folder in a read-write pre-open: not a read-only one, not the host's.
        (env("X", "/workspace"), refused_env),
        (env("X", host_folder), refused_env),
        (env("X", "/cache/../.."), refused_env),
        (env("TOKEN", "secret:other/token"), refused_env),
    ];
    let n = cases.len();
    for (req, expected) in cases {
        let what = format!("{} {:?} {:?}", req.program, req.cwd, req.env);
        let got = run(&lab.broker, req, None).await;
        assert!(got.as_ref().is_err_and(expected), "{what}: {got:?}");
    }
    let lines = lab.captured.lines();
    // The foreign secret is reported twice: as a secret refused, then as the run refused.
    assert_eq!(lines.len(), n + 1, "{lines:?}");
    assert!(lines[1].contains("program-missing"), "{}", lines[1]);
    assert!(!lab.data.join(RUNS_FOLDER).exists(), "no run was prepared");
}

/// The Rust plugin turns cargo's compiler wrappers off, with the empty value, on cargo and
/// rust-analyzer while a project is not trusted: the run starts with both. Any other value, any
/// other casing and any toolchain are still refused.
#[tokio::test]
async fn an_empty_compiler_wrapper_is_passed_and_any_other_is_refused() {
    let lab = lab();
    let (program, args) = shell();
    let mut command = request(&program.name, args);
    for name in ["RUSTC_WRAPPER", "RUSTC_WORKSPACE_WRAPPER"] {
        command.env.push((name.into(), String::new()));
    }
    let out = run(&lab.broker, command, None).await.unwrap();
    assert_eq!(
        out.exit_code,
        Some(0),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    if cfg!(unix) {
        let text = String::from_utf8_lossy(&out.stdout).into_owned();
        assert!(text.lines().any(|l| l == "RUSTC_WRAPPER="), "{text}");
        assert!(
            text.lines().any(|l| l == "RUSTC_WORKSPACE_WRAPPER="),
            "{text}"
        );
    }
    for (key, value) in [
        ("RUSTC_WRAPPER", "sccache"),
        ("RUSTC_WRAPPER", " "),
        ("rustc_wrapper", ""),
        ("RUSTC_WORKSPACE_WRAPPER", "/cache/wrapper"),
        ("RUSTUP_TOOLCHAIN", "1.89.0"),
        ("RUSTUP_TOOLCHAIN", ""),
    ] {
        let req = Request {
            env: vec![(key.into(), value.into())],
            ..request(&program.name, vec![])
        };
        let got = run(&lab.broker, req, None).await;
        assert!(
            matches!(got, Err(RunError::EnvRefused(_))),
            "{key}={value:?}: {got:?}"
        );
    }
}

#[test]
fn a_missing_optional_program_raises_no_notice_and_a_required_one_does() {
    use papote_core::plugin::missing_program::PROGRAM_MISSING;
    let lab = lab();
    let optional = missing(&lab.broker, "semgrep", "semgrep is gone".into(), true);
    let required = missing(&lab.broker, "rg", "rg is gone".into(), false);
    for e in [&optional, &required] {
        assert!(matches!(e, RunError::ProgramMissing(_)), "{e:?}");
    }
    let lines = lab.captured.lines();
    assert_eq!(lines.len(), 2, "{lines:?}");
    assert!(lines[0].contains("semgrep is gone"), "{}", lines[0]);
    assert!(!lines[0].contains(PROGRAM_MISSING), "{}", lines[0]);
    assert!(lines[1].contains(PROGRAM_MISSING), "{}", lines[1]);
}

#[tokio::test]
async fn a_granted_program_gone_from_its_path_raises_a_notice_only_when_required() {
    use papote_core::plugin::missing_program::PROGRAM_MISSING;
    let lab = lab();
    let gone = lab.data.join("no-such-program");
    lab.broker.set_programs(vec![
        GrantedProgram::new("needed", Some(gone.clone())),
        GrantedProgram::new("fallback", Some(gone)).optional(),
    ]);
    for name in ["fallback", "needed"] {
        let got = run(&lab.broker, request(name, vec![]), None).await;
        assert!(matches!(got, Err(RunError::ProgramMissing(_))), "{got:?}");
    }
    let lines = lab.captured.lines();
    assert_eq!(lines.len(), 2, "{lines:?}");
    assert!(!lines[0].contains(PROGRAM_MISSING), "{}", lines[0]);
    assert!(lines[1].contains(PROGRAM_MISSING), "{}", lines[1]);
}

#[test]
fn path_variables_in_arguments_are_replaced_as_text() {
    let lab = lab();
    let arg = replace_variables(&lab.broker, "--dir=${data}/x ${cache} ${home}");
    let data = lab.data.to_string_lossy();
    let cache = lab.cache.to_string_lossy();
    assert_eq!(arg, format!("--dir={data}/x {cache} ${{home}}"));
}

#[test]
fn a_program_gets_its_own_tool_homes_over_the_plugins_variables() {
    let homes = [
        ProgramHome {
            program: "cargo".into(),
            variable: "CARGO_HOME".into(),
            folder: PathBuf::from("/home/me/.cargo"),
        },
        ProgramHome {
            program: "rust-analyzer".into(),
            variable: "RUSTUP_HOME".into(),
            folder: PathBuf::from("/home/me/.rustup"),
        },
    ];
    let mut extra = vec![
        ("cargo_home".to_owned(), "/data/mine".to_owned()),
        ("RUST_LOG".to_owned(), "info".to_owned()),
    ];
    with_homes(&mut extra, &homes, "cargo");
    let cargo = PathBuf::from("/home/me/.cargo")
        .to_string_lossy()
        .into_owned();
    assert_eq!(
        extra,
        [
            ("RUST_LOG".to_owned(), "info".to_owned()),
            ("CARGO_HOME".to_owned(), cargo),
        ]
    );
    // Another program of the plugin gets none of cargo's.
    let mut other = Vec::new();
    with_homes(&mut other, &homes, "git");
    assert!(other.is_empty());
}

/// A run refused as busy reads none of the secrets its environment names: the place among the
/// runs is taken first, so Activity shows no read for a run that never was.
#[tokio::test]
async fn a_busy_run_reads_no_secret() {
    let l = lab();
    let all = u32::try_from(crate::broker::MAX_RUNS).unwrap();
    let _taken = l.broker.runs.clone().try_acquire_many_owned(all).unwrap();
    let mut req = request(&shell().0.name, shell().1);
    req.env = vec![("TOKEN".into(), "secret:demo/token".into())];
    let got = spawn(&l.broker, req).await;
    assert!(matches!(got, Err(RunError::Busy)), "{:?}", got.err());
    let lines = l.captured.lines();
    assert!(
        !lines
            .iter()
            .any(|line| line.contains(r#""interface":"secrets""#)),
        "{lines:?}"
    );
}

/// Once the runner is ending, nothing starts, even when it could not take every place among
/// the runs in time.
#[tokio::test]
async fn nothing_starts_once_the_runner_is_stopping() {
    let l = lab();
    l.broker.stopping.send_replace(true);
    let got = spawn(&l.broker, request(&shell().0.name, shell().1)).await;
    assert!(
        matches!(&got, Err(RunError::Failed(why)) if why.contains("stopping")),
        "{:?}",
        got.err()
    );
}

/// The runs folder itself swapped for a link: the run fails and nothing is made where it leads.
#[tokio::test]
async fn a_link_as_the_runs_folder_is_not_followed() {
    let l = lab();
    let outside = l._dir.path().join("outside-runs");
    std::fs::create_dir_all(&outside).unwrap();
    crate::broker::tests::link_to(&l.data.join(RUNS_FOLDER), &outside).await;
    let made = RunFolders::make(&l.broker, "cmd").await;
    assert!(made.is_err(), "a run's folders made through a link");
    assert_eq!(std::fs::read_dir(&outside).unwrap().count(), 0);
}

/// A link the component left at the next run's name, in its own `${data}`, is not followed:
/// the run fails, nothing is made where it leads, and the link is left alone.
#[tokio::test]
async fn a_link_at_the_next_runs_folder_is_not_followed() {
    let l = lab();
    let outside = l._dir.path().join("outside");
    std::fs::create_dir_all(&outside).unwrap();
    let runs = l.data.join(RUNS_FOLDER);
    std::fs::create_dir_all(&runs).unwrap();
    let next = run_folders::run_folder_name(l.broker.run_count.load(Ordering::Relaxed));
    crate::broker::tests::link_to(&runs.join(&next), &outside).await;
    let made = RunFolders::make(&l.broker, "cmd").await;
    assert!(made.is_err(), "a run's folders made through a link");
    assert_eq!(std::fs::read_dir(&outside).unwrap().count(), 0);
    assert!(
        std::fs::symlink_metadata(runs.join(&next)).is_ok(),
        "left alone"
    );
}
