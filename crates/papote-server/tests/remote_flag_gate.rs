//! The real `papote-server` binary and the experimental `remoteBackend` flag: remote mode
//! starts only with the flag on in `experimental.json` or `--experimental remote-backend`; the
//! local sidecar needs neither.

// Test helpers panic on a broken setup: that is a failing test, as an unwrap in a #[test] is.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use crate::common::TOKEN;
use papote_process::{Io, Spec};
use std::time::Duration;
use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};

fn free_port() -> u16 {
    let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    l.local_addr().unwrap().port()
}

/// Starts the server over a fresh data folder holding `file` as `experimental.json` (when
/// given) with `extra` after the arguments of a remote start on 127.0.0.1; answers whether it
/// reached `ready`, and what it said on `failed`.
async fn start(file: Option<&str>, extra: &[&str], remote: bool) -> (bool, String) {
    start_keyed(file, extra, remote, TOKEN).await
}

/// [`start`] with `key` as the first line of standard input.
async fn start_keyed(
    file: Option<&str>,
    extra: &[&str],
    remote: bool,
    key: &str,
) -> (bool, String) {
    let run = run(file, extra, remote, key).await;
    (run.ready, run.said)
}

/// One start of the server, ended: its verdict, all it wrote on standard error, and its data
/// folder as it left it.
struct Run {
    ready: bool,
    said: String,
    errors: String,
    dir: tempfile::TempDir,
}

impl Run {
    /// The names of the files in the data folder that start with `experimental.json`.
    fn flag_files(&self) -> Vec<String> {
        let all = std::fs::read_dir(self.dir.path().join("data")).unwrap();
        let mut names: Vec<String> = all
            .flatten()
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .filter(|n| n.starts_with("experimental.json"))
            .collect();
        names.sort();
        names
    }
}

async fn run(file: Option<&str>, extra: &[&str], remote: bool, key: &str) -> Run {
    let dir = tempfile::tempdir().unwrap();
    let data = dir.path().join("data");
    std::fs::create_dir_all(&data).unwrap();
    if let Some(text) = file {
        std::fs::write(data.join("experimental.json"), text).unwrap();
    }
    let port = free_port();
    let mut spec = Spec::new(env!("CARGO_BIN_EXE_papote-server"))
        .arg("--data-dir")
        .arg(&data)
        .args(["--provider", "demo", "--exit-on-stdin-close"]);
    spec = if remote {
        let public = format!("http://127.0.0.1:{port}");
        spec.args(["--listen", &format!("127.0.0.1:{port}")])
            .args(["--public-origin", &public])
    } else {
        spec.args(["--port", &port.to_string()])
    };
    let spec = spec
        .args(extra)
        .stdin(Io::Piped)
        .stdout(Io::Piped)
        .stderr(Io::Piped);
    let mut child = papote_process::spawn(&spec).unwrap();
    let mut stdin = child.take_stdin().unwrap();
    // The refusal comes before the key is read: the pipe may already be closed.
    let _ = stdin.write_all(format!("{key}\n").as_bytes()).await;
    let _ = stdin.flush().await;
    // Read as it comes, so a server that says a lot never waits on a full pipe.
    let mut stderr = child.take_stderr().unwrap();
    let errors = tokio::spawn(async move {
        let mut all = Vec::new();
        let _ = stderr.read_to_end(&mut all).await;
        String::from_utf8_lossy(&all).into_owned()
    });
    let mut lines = BufReader::new(child.take_stdout().unwrap()).lines();
    let (ready, said) = tokio::time::timeout(Duration::from_secs(120), async {
        while let Ok(Some(line)) = lines.next_line().await {
            if line.contains("\"event\":\"ready\"") {
                return (true, line);
            }
            if line.contains("\"event\":\"failed\"") {
                return (false, line);
            }
        }
        (false, "the server's output ended".to_owned())
    })
    .await
    .expect("the server gave no verdict");
    drop(stdin);
    // Bounded, to say what was stuck: the server's stop takes 8 s at most.
    let ended = tokio::time::timeout(Duration::from_secs(60), child.wait()).await;
    let _ = ended.expect("the server, or a process it started, still ran after its stdin closed");
    let errors = tokio::time::timeout(Duration::from_secs(60), errors).await;
    let errors = errors.expect("the server's stderr stayed open after it exited");
    let errors = errors.unwrap();
    Run {
        ready,
        said,
        errors,
        dir,
    }
}

#[tokio::test]
async fn a_damaged_flags_file_is_set_aside_and_said_at_start_never_reset_in_silence() {
    let damaged = "{ remoteBackend: tru";
    // The local sidecar, then a remote start the command line opts in: both start on the
    // defaults, say that the file was damaged and keep it under another name.
    let opted_in: &[&str] = &["--experimental", "remote-backend"];
    for (remote, extra) in [(false, &[] as &[&str]), (true, opted_in)] {
        let got = run(Some(damaged), extra, remote, TOKEN).await;
        assert!(got.ready, "remote {remote}: {}", got.said);
        let said = got
            .errors
            .lines()
            .find(|l| l.contains("every experimental feature has its default"));
        let said = said.unwrap_or_else(|| panic!("no warning in:\n{}", got.errors));
        assert!(
            said.contains("experimental.json") && said.contains("kept as"),
            "{said}"
        );
        let files = got.flag_files();
        assert_eq!(files.len(), 1, "{files:?}");
        assert!(files[0].starts_with("experimental.json.bad-"), "{files:?}");
    }
    // A remote start it does not opt in is refused before the data folder's lock is held:
    // the file is left exactly as it was.
    let got = run(Some(damaged), &[], true, TOKEN).await;
    assert!(!got.ready, "{}", got.said);
    assert_eq!(got.flag_files(), ["experimental.json"]);
    let kept = std::fs::read_to_string(got.dir.path().join("data/experimental.json")).unwrap();
    assert_eq!(kept, damaged);
}

#[tokio::test]
async fn remote_mode_is_refused_while_the_flag_is_off_and_says_what_to_do() {
    for file in [None, Some("{\"remoteBackend\":false}"), Some("{}")] {
        let (started, said) = start(file, &[], true).await;
        assert!(!started, "{file:?}: {said}");
        assert!(said.contains("--experimental remote-backend"), "{said}");
        assert!(said.contains("Settings › Experimental"), "{said}");
    }
}

#[tokio::test]
async fn remote_mode_starts_with_the_flag_in_the_file_or_on_the_command_line() {
    let (started, said) = start(Some("{\"remoteBackend\":true}"), &[], true).await;
    assert!(started, "the file: {said}");
    let (started, said) = start(None, &["--experimental", "remote-backend"], true).await;
    assert!(started, "the command line: {said}");
}

#[tokio::test]
async fn a_remote_backend_refuses_a_key_that_is_plainly_not_random_and_the_sidecar_does_not() {
    let flag = ["--experimental", "remote-backend"];
    let weak = ["0".repeat(64), "ab".repeat(32), "12345678".repeat(8)];
    for key in &weak {
        let (started, said) = start_keyed(None, &flag, true, key).await;
        assert!(!started, "a weak key started a remote backend");
        assert!(said.contains("openssl rand -hex 32"), "{said}");
        assert!(!said.contains(&key[..32]), "the refusal shows the key");
    }
    // The sidecar's token is made by the app: any well-formed one is taken.
    let (started, said) = start_keyed(None, &[], false, &weak[0]).await;
    assert!(started, "{said}");
    // A random-looking key starts the remote backend.
    let (started, said) = start_keyed(None, &flag, true, TOKEN).await;
    assert!(started, "{said}");
}

#[tokio::test]
async fn the_local_sidecar_needs_no_flag_and_an_unknown_name_is_refused() {
    let (started, said) = start(None, &[], false).await;
    assert!(started, "{said}");
    let (started, said) = start(None, &["--experimental", "teleport"], false).await;
    assert!(!started && said.contains("unknown experimental"), "{said}");
}
