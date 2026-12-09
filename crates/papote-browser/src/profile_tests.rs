//! Which profile a start is on: when it falls back to a temporary one, how that folder is named
//! and when it goes. No browser runs here: the launch is a stand-in that answers what each test
//! scripts for it (`tests/temp_profile.rs` does it with a real one).

use crate::BrowserError;
use crate::profile::{TempProfile, falls_back, held, launch_on, sweep, temp_profiles_dir};
use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::Duration;

/// A browser that left before opening its channel with exit code `code` (`None`: the exit was
/// not seen, or a signal ended it).
fn exited_with(code: Option<i32>) -> BrowserError {
    BrowserError::ExitedEarly {
        browser: "Microsoft Edge".into(),
        status: match code {
            Some(code) => format!("exit code: {code}"),
            None => "its debugging channel closed".into(),
        },
        code,
        output: String::new(),
    }
}

/// A browser that left before opening its channel: with a success status (its command line
/// handed to the browser holding the profile), or with a failure's (a crash).
fn exited(success: bool) -> BrowserError {
    exited_with(Some(if success { 0 } else { 1 }))
}

fn timed_out() -> BrowserError {
    BrowserError::StartTimeout {
        browser: "Microsoft Edge".into(),
        seconds: 30,
        output: String::new(),
    }
}

/// A launch that answers `results` in order and notes each folder it was given, with whether
/// the folder was there.
struct Launches {
    results: Mutex<VecDeque<Result<&'static str, BrowserError>>>,
    seen: Mutex<Vec<(PathBuf, bool)>>,
}

impl Launches {
    fn new(results: impl IntoIterator<Item = Result<&'static str, BrowserError>>) -> Self {
        Self {
            results: Mutex::new(results.into_iter().collect()),
            seen: Mutex::new(Vec::new()),
        }
    }

    async fn launch(&self, folder: PathBuf) -> Result<&'static str, BrowserError> {
        let there = folder.is_dir();
        self.seen.lock().expect("seen").push((folder, there));
        let next = self.results.lock().expect("results").pop_front();
        next.expect("a launch the test did not script")
    }

    fn folders(&self) -> Vec<PathBuf> {
        let seen = self.seen.lock().expect("seen");
        seen.iter().map(|(folder, _)| folder.clone()).collect()
    }
}

/// A data folder with its shared profile (not created) and its temporary profiles' folder.
struct Folders {
    data: tempfile::TempDir,
    shared: PathBuf,
    temp: PathBuf,
}

fn folders() -> Folders {
    let data = tempfile::tempdir().expect("a folder");
    let shared = crate::profile_dir(data.path());
    let temp = temp_profiles_dir(data.path());
    Folders { data, shared, temp }
}

/// A start on `f`'s profiles with `launches` as the launch.
async fn start(
    f: &Folders,
    shared_held: bool,
    launches: &Launches,
) -> Result<(&'static str, Option<TempProfile>), BrowserError> {
    launch_on(&f.shared, &f.temp, shared_held, |folder| {
        launches.launch(folder)
    })
    .await
}

/// The names under `folder`, sorted; none when it is not there.
fn names(folder: &Path) -> Vec<String> {
    let Ok(entries) = std::fs::read_dir(folder) else {
        return Vec::new();
    };
    let mut names: Vec<String> = entries
        .flatten()
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    names
}

/// Waits up to 5 s for `folder` to hold nothing.
async fn emptied(folder: &Path) -> bool {
    for _ in 0..100 {
        if names(folder).is_empty() {
            return true;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    false
}

#[test]
fn only_the_exits_of_a_held_profile_fall_back() {
    // Handed over to the holder (0), or held and not handed over (21).
    assert!(falls_back(&exited_with(Some(0))));
    assert!(falls_back(&exited_with(Some(21))));
    let stay = [
        // Crashes: a failure, an access violation on Windows, an abort's code; no code at all.
        exited_with(Some(1)),
        exited_with(Some(-1_073_741_819)),
        exited_with(Some(134)),
        exited_with(None),
        timed_out(),
        BrowserError::NotFound {
            seen: "the default browser is Firefox".into(),
        },
        BrowserError::SettingMissing {
            path: PathBuf::from("/nowhere/browser"),
        },
        BrowserError::Profile {
            path: PathBuf::from("/nowhere/profile"),
            source: std::io::Error::other("denied"),
        },
        BrowserError::ChannelClosed,
        BrowserError::BadMessage,
        BrowserError::Lookup("the registry could not be read".into()),
    ];
    for error in stay {
        assert!(!falls_back(&error), "{error}");
    }
}

#[tokio::test]
async fn a_free_shared_profile_is_used_and_no_folder_is_made() {
    let f = folders();
    let launches = Launches::new([Ok("engine")]);
    let (engine, temp) = start(&f, false, &launches).await.expect("starts");
    assert_eq!(engine, "engine");
    assert!(temp.is_none());
    assert_eq!(launches.folders(), std::slice::from_ref(&f.shared));
    assert!(!f.temp.exists(), "nothing is made until it is needed");
}

#[tokio::test]
async fn a_shared_profile_seen_held_is_not_started_on() {
    let f = folders();
    let launches = Launches::new([Ok("engine")]);
    let (_, temp) = start(&f, true, &launches).await.expect("starts");
    let temp = temp.expect("a temporary profile");
    let seen = launches.seen.lock().expect("seen").clone();
    assert_eq!(seen, [(temp.dir().to_owned(), true)], "one launch, there");
    assert_eq!(temp.dir().parent(), Some(f.temp.as_path()));
    temp.remove().await;
}

#[tokio::test]
async fn a_start_handed_to_another_browser_is_retried_once_on_a_temporary_profile() {
    let f = folders();
    for code in [0, 21] {
        let launches = Launches::new([Err(exited_with(Some(code))), Ok("engine")]);
        let (engine, temp) = start(&f, false, &launches).await.expect("starts");
        assert_eq!(engine, "engine");
        let temp = temp.expect("a temporary profile");
        assert_eq!(
            launches.folders(),
            [f.shared.clone(), temp.dir().to_owned()]
        );
        assert!(temp.dir().is_dir());
        temp.remove().await;
    }
}

#[tokio::test]
async fn other_failures_on_the_shared_profile_are_answered_as_they_are() {
    for (error, said) in [
        (exited(false), "exit code: 1"),
        (timed_out(), "did not open its debugging channel"),
        (BrowserError::ChannelClosed, "channel is closed"),
    ] {
        let f = folders();
        let launches = Launches::new([Err(error)]);
        let failed = start(&f, false, &launches).await.map(|_| ());
        let why = failed.expect_err("no retry").to_string();
        assert!(why.contains(said), "{why}");
        let one = std::slice::from_ref(&f.shared);
        assert_eq!(launches.folders(), one, "one launch");
        assert!(!f.temp.exists(), "no temporary profile was made");
    }
}

#[tokio::test]
async fn a_failed_retry_is_answered_and_its_folder_removed() {
    // The same exit again on the temporary profile: the program is no browser. One retry only.
    for second in [exited(true), timed_out()] {
        let f = folders();
        let said = second.to_string();
        let launches = Launches::new([Err(exited(true)), Err(second)]);
        let failed = start(&f, false, &launches).await.map(|_| ());
        assert_eq!(failed.expect_err("the retry failed").to_string(), said);
        assert_eq!(launches.folders().len(), 2, "one retry");
        assert_eq!(names(&f.temp), Vec::<String>::new());
    }
}

#[tokio::test]
async fn the_next_start_tries_the_shared_profile_again() {
    let f = folders();
    let launches = Launches::new([Err(exited(true)), Ok("first"), Ok("second")]);
    let (_, temp) = start(&f, false, &launches).await.expect("starts");
    temp.expect("a temporary profile").remove().await;
    // The other browser is gone: nothing was kept of the fallback.
    let (engine, temp) = start(&f, false, &launches).await.expect("starts");
    assert_eq!(engine, "second");
    assert!(temp.is_none());
    assert_eq!(launches.folders().last(), Some(&f.shared));
    assert_eq!(names(&f.temp), Vec::<String>::new());
}

#[tokio::test]
async fn temporary_profiles_are_distinct_folders_under_the_data_folder() {
    let f = folders();
    assert_eq!(
        f.temp,
        f.data.path().join("browser").join("temp-profiles"),
        "beside the shared profile, in Papote's data folder"
    );
    let one = TempProfile::create(&f.temp).await.expect("made");
    let two = TempProfile::create(&f.temp).await.expect("made");
    assert_ne!(one.dir(), two.dir());
    for temp in [&one, &two] {
        assert!(temp.dir().is_dir());
        assert_eq!(temp.dir().parent(), Some(f.temp.as_path()));
        assert_ne!(temp.dir(), f.shared);
        let name = temp.dir().file_name().expect("a name").to_string_lossy();
        let process = format!("{}-", std::process::id());
        assert!(name.starts_with(&process), "{name}");
    }
    one.remove().await;
    two.remove().await;
}

#[tokio::test]
async fn a_removed_profile_leaves_nothing() {
    let f = folders();
    let temp = TempProfile::create(&f.temp).await.expect("made");
    std::fs::create_dir(temp.dir().join("Default")).expect("a folder in it");
    std::fs::write(temp.dir().join("Default").join("Cookies"), b"x").expect("a file in it");
    assert_eq!(names(&f.temp).len(), 2, "the folder and its lock file");
    temp.remove().await;
    assert_eq!(names(&f.temp), Vec::<String>::new());
}

#[tokio::test]
async fn a_dropped_profile_is_removed_in_the_background() {
    let f = folders();
    let temp = TempProfile::create(&f.temp).await.expect("made");
    std::fs::write(temp.dir().join("Local State"), b"{}").expect("a file in it");
    drop(temp);
    assert!(emptied(&f.temp).await, "left: {:?}", names(&f.temp));
}

#[test]
fn a_profile_dropped_outside_a_runtime_is_removed_at_once() {
    let f = folders();
    let runtime = tokio::runtime::Builder::new_current_thread()
        .build()
        .expect("a runtime");
    let temp = runtime
        .block_on(TempProfile::create(&f.temp))
        .expect("made");
    drop(runtime);
    drop(temp);
    assert_eq!(names(&f.temp), Vec::<String>::new());
}

#[tokio::test]
async fn a_sweep_removes_what_a_killed_server_left_and_nothing_in_use() {
    let f = folders();
    // Left by a server that was killed: a profile and its lock file, which nothing locks.
    let left = f.temp.join("4242-0");
    std::fs::create_dir_all(left.join("Default")).expect("a left profile");
    std::fs::write(left.join("Default").join("Cookies"), b"x").expect("a file in it");
    std::fs::write(f.temp.join("4242-0.lock"), b"").expect("its lock file");
    // In use: an engine of this server keeps it.
    let used = TempProfile::create(&f.temp).await.expect("made");
    // Not a temporary profile's: no lock file names it.
    std::fs::create_dir(f.temp.join("other")).expect("another folder");

    sweep(&f.temp).await;
    let used_name = used.dir().file_name().expect("a name").to_string_lossy();
    let mut kept = vec![
        used_name.to_string(),
        format!("{used_name}.lock"),
        "other".to_owned(),
    ];
    kept.sort();
    assert_eq!(names(&f.temp), kept);

    used.remove().await;
    assert_eq!(names(&f.temp), ["other"]);
}

#[tokio::test]
async fn a_sweep_of_a_missing_folder_does_nothing() {
    let f = folders();
    sweep(&f.temp).await;
    assert!(!f.temp.exists());
}

#[test]
fn a_profile_no_browser_ever_used_is_not_held() {
    let f = folders();
    assert!(!held(&f.shared), "no folder");
    std::fs::create_dir_all(&f.shared).expect("the profile");
    assert!(!held(&f.shared), "no lock in it");
}

/// Chromium's hold on a profile on Windows, made by hand: `lockfile` open for writing, shared
/// for reading only (`tests/temp_profile.rs` checks a real browser holds it so).
#[cfg(windows)]
#[test]
fn a_lockfile_a_process_keeps_open_is_a_hold_and_one_left_behind_is_not() {
    use std::os::windows::fs::OpenOptionsExt;
    /// `FILE_SHARE_READ`.
    const SHARE_READ: u32 = 1;
    let f = folders();
    std::fs::create_dir_all(&f.shared).expect("the profile");
    let lockfile = f.shared.join("lockfile");
    let kept = std::fs::OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(true)
        .share_mode(SHARE_READ)
        .open(&lockfile)
        .expect("the lock");
    assert!(held(&f.shared), "a process has it open");
    drop(kept);
    assert!(lockfile.is_file(), "left behind, as after a power cut");
    assert!(!held(&f.shared), "nothing has it open");
}
