//! Settings files a cloned repository plants (wiki: Threat model, hostile party 5): a link in
//! place of the file, of its folder or of the save's temporary file, a FIFO, a file past the
//! cap. None is read through or written through.

// A broken test setup panics: that is a failing test.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use super::settings_tests::{host, ws};
use papote_core::plugin::PluginHost;
use papote_core::plugin::settings::{MAX_FILE, SettingsError, SettingsRefusal};
use serde_json::json;
use std::path::Path;

/// A link at `link` to the folder `target`: a junction on Windows, which needs no privilege.
fn link_dir(target: &Path, link: &Path) {
    #[cfg(unix)]
    std::os::unix::fs::symlink(target, link).unwrap();
    #[cfg(windows)]
    {
        let spec = papote_process::Spec::new("cmd").args([
            std::ffi::OsStr::new("/D"),
            "/C".as_ref(),
            "mklink".as_ref(),
            "/J".as_ref(),
            link.as_os_str(),
            target.as_os_str(),
        ]);
        let limits = papote_process::Limits {
            timeout: std::time::Duration::from_secs(20),
            max_output: 4096,
        };
        // Run on a thread of its own: the tests run within a runtime already.
        let done = std::thread::scope(|s| {
            s.spawn(|| {
                tokio::runtime::Builder::new_current_thread()
                    .enable_all()
                    .build()
                    .unwrap()
                    .block_on(papote_process::run(&spec, limits))
            })
            .join()
            .unwrap()
        })
        .unwrap();
        assert!(done.status.is_some_and(|s| s.success()), "{done:?}");
    }
}

/// A symbolic link at `link` to the file `target`; `false` where one cannot be made (Windows
/// without Developer Mode), and the case is skipped.
fn link_file(target: &Path, link: &Path) -> bool {
    #[cfg(unix)]
    let made = std::os::unix::fs::symlink(target, link);
    #[cfg(windows)]
    let made = std::os::windows::fs::symlink_file(target, link);
    match made {
        Ok(()) => true,
        Err(e) => {
            eprintln!("skipped: cannot make a symbolic link here ({e})");
            false
        }
    }
}

#[tokio::test]
async fn a_save_never_writes_through_a_name_planted_beside_the_file() {
    let dir = tempfile::tempdir().unwrap();
    let folder = dir.path().join("work");
    let settings = folder.join(".papote/settings");
    std::fs::create_dir_all(&settings).unwrap();
    let outside = dir.path().join("bashrc");
    std::fs::write(&outside, "keep").unwrap();
    // The temporary name the save used before, planted as a hard link to a file of the
    // person's (a hard link needs no privilege on any system; a symbolic one is refused alike).
    std::fs::hard_link(&outside, settings.join(".tidy.json.tmp")).unwrap();
    let (host, _) = host(dir.path(), &folder);
    let page = host
        .write_setting(&ws(), "tidy", "maxKB", Some(json!(512)))
        .await
        .unwrap();
    assert_eq!(page.settings.values["maxKB"], 512);
    assert_eq!(std::fs::read_to_string(&outside).unwrap(), "keep");
    assert_eq!(
        std::fs::read_to_string(settings.join("tidy.json")).unwrap(),
        "{\n  \"maxKB\": 512\n}\n"
    );
}

#[tokio::test]
async fn a_linked_settings_folder_is_neither_read_nor_written() {
    let dir = tempfile::tempdir().unwrap();
    let folder = dir.path().join("work");
    std::fs::create_dir_all(folder.join(".papote")).unwrap();
    let outside = dir.path().join("elsewhere");
    std::fs::create_dir_all(&outside).unwrap();
    std::fs::write(outside.join("tidy.json"), r#"{ "maxKB": 7 }"#).unwrap();
    link_dir(&outside, &folder.join(".papote").join("settings"));
    let (host, _) = host(dir.path(), &folder);

    let page = host.settings(&ws(), "tidy").unwrap();
    assert_eq!(page.settings.values["maxKB"], 256, "not read through");
    let why = page.settings.file_error.unwrap();
    assert!(why.contains("link"), "{why}");

    let refused = host
        .write_setting(&ws(), "tidy", "maxKB", Some(json!(9)))
        .await;
    assert!(
        matches!(
            refused,
            Err(SettingsError::Refused {
                reason: SettingsRefusal::FileInvalid,
                ..
            })
        ),
        "{refused:?}"
    );
    let reset = host.write_setting(&ws(), "tidy", "maxKB", None).await;
    assert!(reset.is_err(), "nothing is deleted through the link");
    assert_eq!(
        std::fs::read_to_string(outside.join("tidy.json")).unwrap(),
        r#"{ "maxKB": 7 }"#
    );
    let names: Vec<_> = std::fs::read_dir(&outside).unwrap().flatten().collect();
    assert_eq!(names.len(), 1, "nothing written beside it");
}

#[tokio::test]
async fn a_linked_dot_papote_is_not_followed_either() {
    let dir = tempfile::tempdir().unwrap();
    let folder = dir.path().join("work");
    std::fs::create_dir_all(&folder).unwrap();
    let outside = dir.path().join("elsewhere");
    std::fs::create_dir_all(outside.join("settings")).unwrap();
    std::fs::write(outside.join("settings/tidy.json"), r#"{ "maxKB": 7 }"#).unwrap();
    link_dir(&outside, &folder.join(".papote"));
    let (host, _) = host(dir.path(), &folder);
    let page = host.settings(&ws(), "tidy").unwrap();
    assert_eq!(page.settings.values["maxKB"], 256);
    assert!(page.settings.file_error.is_some());
}

#[tokio::test]
async fn a_settings_file_that_is_a_link_is_not_read() {
    let dir = tempfile::tempdir().unwrap();
    let folder = dir.path().join("work");
    let settings = folder.join(".papote/settings");
    std::fs::create_dir_all(&settings).unwrap();
    let outside = dir.path().join("secret.json");
    std::fs::write(&outside, r#"{ "maxKB": 7 }"#).unwrap();
    if !link_file(&outside, &settings.join("tidy.json")) {
        return;
    }
    let (host, _) = host(dir.path(), &folder);
    let page = host.settings(&ws(), "tidy").unwrap();
    assert_eq!(page.settings.values["maxKB"], 256);
    let why = page.settings.file_error.unwrap();
    assert!(why.contains("link"), "{why}");
}

#[tokio::test]
async fn a_file_over_the_cap_is_ignored_whole() {
    let dir = tempfile::tempdir().unwrap();
    let folder = dir.path().join("work");
    let settings = folder.join(".papote/settings");
    std::fs::create_dir_all(&settings).unwrap();
    let big = format!("{{ \"maxKB\": 7 {} }}", " ".repeat(MAX_FILE as usize));
    std::fs::write(settings.join("tidy.json"), big).unwrap();
    let (host, _) = host(dir.path(), &folder);
    let page = host.settings(&ws(), "tidy").unwrap();
    assert_eq!(page.settings.values["maxKB"], 256);
    assert!(page.settings.file_error.unwrap().contains("KiB"));
}

/// A FIFO in place of the file: opening it for reading would wait for a writer for ever.
#[cfg(unix)]
#[tokio::test]
async fn a_fifo_in_place_of_the_file_does_not_hang_the_read() {
    let dir = tempfile::tempdir().unwrap();
    let folder = dir.path().join("work");
    let settings = folder.join(".papote/settings");
    std::fs::create_dir_all(&settings).unwrap();
    let fifo = std::ffi::CString::new(
        settings
            .join("tidy.json")
            .to_str()
            .unwrap()
            .as_bytes()
            .to_vec(),
    )
    .unwrap();
    // SAFETY: `fifo` is a NUL-terminated path that outlives the call.
    #[allow(unsafe_code)] // reason: libc's mkfifo; std makes no FIFO.
    let made = unsafe { libc::mkfifo(fifo.as_ptr(), 0o600) };
    assert_eq!(made, 0);
    let (host, _) = host(dir.path(), &folder);
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let _ = tx.send(host.settings(&ws(), "tidy").map(|p| p.settings.file_error));
    });
    let read = rx
        .recv_timeout(std::time::Duration::from_secs(5))
        .expect("the read returned");
    assert!(read.unwrap().unwrap().contains("regular file"));
}

/// `slot.list` and `slot.call` run on the async threads: the settings they need are read in
/// `spawn_blocking`, never on the thread that awaits them (a current-thread runtime here).
#[tokio::test]
async fn a_slot_list_reads_no_settings_file_on_the_async_thread() {
    use crate::settings_file::LOOKS_HERE;
    let dir = tempfile::tempdir().unwrap();
    let folder = dir.path().join("work");
    std::fs::create_dir_all(&folder).unwrap();
    let (host, _) = host(dir.path(), &folder);
    // Telling the folder read the file: forget it, as a start after a restart would find it.
    host.inner.settings.lock().unwrap().clear();
    let inner = std::sync::Arc::downgrade(&host.inner);
    LOOKS_HERE.with(|n| n.set(0));
    let params = json!({ "slot": "shell.menu" });
    let _ = crate::slot_lists::slot_list(inner.clone(), ws(), "tidy".into(), params.clone()).await;
    let _ = crate::slot_calls::slot_call(inner, ws(), "tidy".into(), params).await;
    assert_eq!(LOOKS_HERE.with(std::cell::Cell::get), 0);
    assert!(
        host.inner.settings.lock().unwrap().len() == 1,
        "read, off the async thread"
    );
}

/// The watcher looks only at plugins still added: the entry of one gone is dropped.
#[tokio::test]
async fn the_watcher_drops_what_it_holds_of_a_plugin_no_longer_added() {
    let dir = tempfile::tempdir().unwrap();
    let folder = dir.path().join("work");
    std::fs::create_dir_all(&folder).unwrap();
    let (host, _) = host(dir.path(), &folder);
    let tidy = host.inner.settings.lock().unwrap().values().next().cloned();
    let other = papote_core::ids::WorkspaceSlug::parse("gone").unwrap();
    host.inner
        .settings
        .lock()
        .unwrap()
        .insert((other, "tidy".into()), tidy.unwrap());
    host.inner.clone().watch_settings_once();
    let held: Vec<_> = host
        .inner
        .settings
        .lock()
        .unwrap()
        .keys()
        .cloned()
        .collect();
    assert_eq!(held, vec![(ws(), "tidy".to_owned())]);
}
