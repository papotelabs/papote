//! One compile per plugin: a start during a compile waits for it, a later start reuses it
//! until the component changes, a failed one is tried again. With fake compiles, so the order
//! is the test's, not the machine's speed.

// A broken test setup panics: that is a failing test.
#![allow(clippy::unwrap_used)]

use super::*;
use std::sync::atomic::{AtomicUsize, Ordering};
use tokio::sync::oneshot;

fn stamp(len: u64) -> Stamp {
    at("backend.wasm", len)
}

fn at(path: &str, len: u64) -> Stamp {
    Stamp {
        path: PathBuf::from(path),
        len,
        modified: None,
    }
}

/// A compile that ends with `outcome` when `release` fires, counting its runs.
fn held(
    runs: &Arc<AtomicUsize>,
    outcome: Outcome,
) -> (
    oneshot::Sender<()>,
    impl FnOnce() -> std::pin::Pin<Box<dyn Future<Output = Outcome> + Send>>,
) {
    let (release, wait) = oneshot::channel::<()>();
    let runs = runs.clone();
    let job = move || {
        runs.fetch_add(1, Ordering::SeqCst);
        Box::pin(async move {
            let _ = wait.await;
            outcome
        }) as std::pin::Pin<Box<dyn Future<Output = Outcome> + Send>>
    };
    (release, job)
}

#[tokio::test]
async fn a_start_during_a_compile_waits_for_it_and_compiles_nothing_more() {
    let compiles = Compiles::default();
    let runs = Arc::new(AtomicUsize::new(0));
    let (release, job) = held(&runs, Ok("abc".into()));
    // The compile at add time, under way.
    let at_add = compiles.get_or_start("boxed", stamp(1), job);
    // A start comes meanwhile, from another workspace: it gets the same compile.
    let (_unused, second) = held(&runs, Ok("other".into()));
    let at_start = compiles.get_or_start("boxed", stamp(1), second);
    let waiting = tokio::spawn(finished(at_start));
    tokio::task::yield_now().await;
    assert!(!waiting.is_finished(), "the start waits for the compile");

    release.send(()).unwrap();
    assert_eq!(waiting.await.unwrap(), Ok("abc".into()));
    assert_eq!(finished(at_add).await, Ok("abc".into()));
    assert_eq!(runs.load(Ordering::SeqCst), 1, "compiled once");
}

#[tokio::test]
async fn a_later_start_reuses_the_compile_until_the_component_changes() {
    let compiles = Compiles::default();
    let runs = Arc::new(AtomicUsize::new(0));
    let (release, job) = held(&runs, Ok("abc".into()));
    release.send(()).unwrap();
    assert_eq!(
        finished(compiles.get_or_start("boxed", stamp(1), job)).await,
        Ok("abc".into())
    );

    let (_r, again) = held(&runs, Ok("never".into()));
    assert_eq!(
        finished(compiles.get_or_start("boxed", stamp(1), again)).await,
        Ok("abc".into())
    );
    assert_eq!(runs.load(Ordering::SeqCst), 1, "the second start used it");

    // Another plugin has a compile of its own.
    let (r, other) = held(&runs, Ok("def".into()));
    r.send(()).unwrap();
    assert_eq!(
        finished(compiles.get_or_start("other", stamp(1), other)).await,
        Ok("def".into())
    );

    // The component rebuilt: compiled again.
    let (r, rebuilt) = held(&runs, Ok("ghi".into()));
    r.send(()).unwrap();
    assert_eq!(
        finished(compiles.get_or_start("boxed", stamp(2), rebuilt)).await,
        Ok("ghi".into())
    );
    assert_eq!(runs.load(Ordering::SeqCst), 3);
}

#[tokio::test]
async fn a_failed_compile_is_the_waiters_error_and_the_next_start_tries_again() {
    let compiles = Compiles::default();
    let runs = Arc::new(AtomicUsize::new(0));
    let (r, failing) = held(&runs, Err("could not compile its component".into()));
    r.send(()).unwrap();
    assert_eq!(
        finished(compiles.get_or_start("boxed", stamp(1), failing)).await,
        Err("could not compile its component".into())
    );
    let (r, retry) = held(&runs, Ok("abc".into()));
    r.send(()).unwrap();
    assert_eq!(
        finished(compiles.get_or_start("boxed", stamp(1), retry)).await,
        Ok("abc".into())
    );
    assert_eq!(runs.load(Ordering::SeqCst), 2);
}

#[tokio::test]
async fn another_component_file_of_the_same_size_and_time_compiles_again() {
    let compiles = Compiles::default();
    let runs = Arc::new(AtomicUsize::new(0));
    let (r, old) = held(&runs, Ok("old".into()));
    r.send(()).unwrap();
    assert_eq!(
        finished(compiles.get_or_start("boxed", at("old.wasm", 7), old)).await,
        Ok("old".into())
    );
    // The manifest's `component` now names another file, same size and time.
    let (r, new) = held(&runs, Ok("new".into()));
    r.send(()).unwrap();
    assert_eq!(
        finished(compiles.get_or_start("boxed", at("new.wasm", 7), new)).await,
        Ok("new".into())
    );
    assert_eq!(runs.load(Ordering::SeqCst), 2);
}

#[test]
fn the_stamp_holds_the_components_path() {
    let dir = tempfile::tempdir().unwrap();
    let (a, b) = (dir.path().join("a.wasm"), dir.path().join("b.wasm"));
    std::fs::write(&a, "abc").unwrap();
    std::fs::write(&b, "xyz").unwrap();
    let when = SystemTime::UNIX_EPOCH + Duration::from_secs(1_000_000);
    for f in [&a, &b] {
        std::fs::File::options()
            .write(true)
            .open(f)
            .unwrap()
            .set_modified(when)
            .unwrap();
    }
    let (sa, sb) = (Stamp::of(&a).unwrap(), Stamp::of(&b).unwrap());
    assert_eq!(
        (sa.len, sa.modified),
        (sb.len, sb.modified),
        "same metadata"
    );
    assert_ne!(sa, sb, "other file, other stamp");
}

#[test]
fn the_digest_is_the_one_the_runner_printed() {
    let hex = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";
    let printed = format!("runner: note\n{hex}\n");
    assert_eq!(printed_digest(printed.as_bytes()), Some(hex.to_owned()));
    assert_eq!(printed_digest(b""), None);
    assert_eq!(printed_digest(b"compiled\n"), None);
    assert_eq!(printed_digest(hex.to_uppercase().as_bytes()), None);
}

#[test]
fn the_hash_is_the_files_sha256() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("c.wasm");
    std::fs::write(&file, "abc").unwrap();
    assert_eq!(
        sha256_file(&file).unwrap(),
        "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
    );
}

/// A fake runner that ignores its arguments and sleeps for a minute, printing nothing: a
/// `.cmd` on Windows (`ping` waits a second per echo), a shell script elsewhere.
fn sleepy_runner(dir: &Path) -> PathBuf {
    #[cfg(windows)]
    {
        let path = dir.join("sleepy-runner.cmd");
        std::fs::write(&path, "@ping -n 60 127.0.0.1 >nul\r\n").unwrap();
        path
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let path = dir.join("sleepy-runner");
        std::fs::write(&path, "#!/bin/sh\nsleep 60\n").unwrap();
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
        path
    }
}

#[tokio::test]
async fn a_compile_past_its_timeout_is_stopped_and_fails_saying_so() {
    let dir = tempfile::tempdir().unwrap();
    let runner = sleepy_runner(dir.path());
    let began = std::time::Instant::now();
    let outcome = compile_within(
        runner,
        dir.path().join("c.wasm"),
        dir.path().join("cache"),
        Duration::from_millis(500),
    )
    .await;
    let err = outcome.unwrap_err();
    assert!(err.contains("took over 500 ms, so it was stopped"), "{err}");
    // Stopped at the timeout, not after the sleep: the tree was killed.
    assert!(
        began.elapsed() < Duration::from_secs(30),
        "{:?}",
        began.elapsed()
    );
}

/// A fake runner that writes its environment beside it (`env.txt`) and prints a digest.
fn env_dumping_runner(dir: &Path) -> PathBuf {
    let digest = "a".repeat(64);
    #[cfg(windows)]
    {
        let path = dir.join("env-runner.cmd");
        let script = format!("@set > \"%~dp0env.txt\"\r\n@echo {digest}\r\n");
        std::fs::write(&path, script).unwrap();
        path
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let path = dir.join("env-runner");
        let script = format!("#!/bin/sh\nenv > \"$(dirname \"$0\")/env.txt\"\necho {digest}\n");
        std::fs::write(&path, script).unwrap();
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
        path
    }
}

#[tokio::test]
async fn the_compile_gets_the_allow_listed_environment_not_the_servers() {
    // A variable of this process the allow-list leaves out (`USERPROFILE`, `USER`…): the
    // server's own environment holds such ones, tokens included.
    let kept: Vec<String> = crate::native_env::inherited(std::env::vars_os())
        .into_iter()
        .map(|(k, _)| k.to_string_lossy().into_owned())
        .collect();
    let Some(left_out) = std::env::vars()
        .map(|(k, _)| k)
        .find(|k| !k.starts_with('=') && !kept.contains(k))
    else {
        return; // Nothing to leave out in this environment.
    };
    let dir = tempfile::tempdir().unwrap();
    let runner = env_dumping_runner(dir.path());
    let outcome = compile(runner, dir.path().join("c.wasm"), dir.path().join("cache")).await;
    assert_eq!(outcome, Ok("a".repeat(64)));
    let seen = std::fs::read_to_string(dir.path().join("env.txt")).unwrap();
    let names: Vec<&str> = seen.lines().filter_map(|l| l.split('=').next()).collect();
    assert!(
        !names.iter().any(|n| n.eq_ignore_ascii_case(&left_out)),
        "{left_out} reached the compile: {names:?}"
    );
}

#[test]
fn a_timeout_is_said_in_minutes_or_seconds() {
    assert_eq!(spoken(COMPILE_TIMEOUT), "10 minutes");
    assert_eq!(spoken(Duration::from_secs(5)), "5 seconds");
    assert_eq!(spoken(Duration::from_millis(250)), "250 ms");
}
