//! [`RtkCompactor`] against what may sit where `rtk` should: nothing, a folder, a program
//! that is not `rtk` or is another version, one that fails; and a stand-in at the pinned
//! version that compacts. Each stand-in is a script (a `.cmd` on Windows, `sh` elsewhere).

use super::*;
use papote_core::command::runner::{CompactError, Compactor};

/// A script `name` in `dir` that answers `--version` with `version` (nothing if empty, exit 1
/// if `None`), and `pipe -f <filter>` with `short`, or fails when the filter is `fail`.
fn stand_in(dir: &Path, name: &str, version: Option<&str>) -> PathBuf {
    if cfg!(windows) {
        let answer = match version {
            Some("") => "exit /b 0".to_owned(),
            Some(v) => format!("echo {v}& exit /b 0"),
            None => "exit /b 1".to_owned(),
        };
        let path = dir.join(format!("{name}.cmd"));
        let script = format!(
            "@echo off\r\nif \"%1\"==\"--version\" ({answer})\r\n\
             if \"%3\"==\"fail\" (echo broken 1>&2& exit /b 3)\r\necho short\r\n"
        );
        std::fs::write(&path, script).unwrap();
        path
    } else {
        let answer = match version {
            Some("") => "exit 0".to_owned(),
            Some(v) => format!("echo '{v}'; exit 0"),
            None => "exit 1".to_owned(),
        };
        let path = dir.join(name);
        let script = format!(
            "#!/bin/sh\nif [ \"$1\" = --version ]; then {answer}; fi\n\
             if [ \"$3\" = fail ]; then echo broken >&2; exit 3; fi\ncat >/dev/null\necho short\n"
        );
        std::fs::write(&path, script).unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
        }
        path
    }
}

fn unavailable(e: Result<(), CompactError>) -> String {
    match e {
        Err(CompactError::Unavailable(why)) => why,
        other => panic!("not unavailable: {other:?}"),
    }
}

#[tokio::test]
async fn a_missing_rtk_or_a_folder_is_unavailable_for_good() {
    let dir = tempfile::tempdir().unwrap();
    let missing = RtkCompactor::new(dir.path().join(rtk_file_name()), dir.path());
    let why = unavailable(missing.check().await);
    assert!(why.starts_with("not found at "), "{why}");
    // Every compaction after says the same, never runs anything.
    match missing.compact("cargo-test", "raw").await {
        Err(CompactError::Unavailable(again)) => assert_eq!(again, why),
        other => panic!("{other:?}"),
    }

    let folder = dir.path().join("rtk-folder");
    std::fs::create_dir_all(&folder).unwrap();
    let why = unavailable(RtkCompactor::new(folder, dir.path()).check().await);
    assert!(why.starts_with("not found at "), "{why}");
}

#[tokio::test]
async fn another_program_or_version_is_unavailable() {
    let dir = tempfile::tempdir().unwrap();
    let app = dir.path().join("app");
    let cases = [
        (
            "newer",
            Some("rtk 9.9.9"),
            "is rtk 9.9.9, this Papote needs rtk 1.2.0",
        ),
        ("other", Some("ripgrep 14.1.0"), "is \"ripgrep 14.1.0\""),
        ("silent", Some(""), "is silent about its version"),
        ("failing", None, "--version failed"),
    ];
    for (name, version, said) in cases {
        let rtk = stand_in(dir.path(), name, version);
        let why = unavailable(RtkCompactor::expecting(rtk, &app, "1.2.0").check().await);
        assert!(why.contains(said), "{name}: {why}");
    }
}

#[tokio::test]
async fn the_pinned_version_compacts_and_its_failures_are_failures() {
    let dir = tempfile::tempdir().unwrap();
    let app = dir.path().join("app");
    let rtk = stand_in(dir.path(), "rtk-good", Some("rtk 1.2.0"));
    let compactor = RtkCompactor::expecting(rtk, &app, "1.2.0");
    assert_eq!(compactor.check().await.map_err(|e| e.to_string()), Ok(()));
    let out = compactor.compact("cargo-test", "lots of output\n").await;
    assert_eq!(
        out.map(|o| o.trim().to_owned()).ok().as_deref(),
        Some("short")
    );
    // Its home and temporary folders are Papote's own.
    assert!(app.join(COMMAND_RUNS).join("rtk").is_dir());
    match compactor.compact("fail", "raw").await {
        Err(CompactError::Failed(why)) => assert!(why.contains("broken"), "{why}"),
        other => panic!("{other:?}"),
    }
}
