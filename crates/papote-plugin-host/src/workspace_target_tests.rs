use super::*;

const IMAGES: &[&str] = &["png", "jpg", "jpeg"];

pub(crate) fn workspace() -> (tempfile::TempDir, PathBuf) {
    let dir = tempfile::tempdir().expect("temp dir");
    let folder = dir.path().join("ws");
    std::fs::create_dir(&folder).expect("workspace folder");
    (dir, folder)
}

/// A folder `link` in `at` that leads to `to`: a symlink, or a junction on Windows (no
/// privilege needed).
#[cfg(unix)]
pub(crate) fn link(at: &Path, to: &Path) {
    std::os::unix::fs::symlink(to, at).expect("symlink");
}

#[cfg(windows)]
pub(crate) fn link(at: &Path, to: &Path) {
    let spec = papote_process::Spec::new("cmd").args([
        std::ffi::OsStr::new("/D"),
        "/C".as_ref(),
        "mklink".as_ref(),
        "/J".as_ref(),
        at.as_os_str(),
        to.as_os_str(),
    ]);
    let limits = papote_process::Limits {
        timeout: std::time::Duration::from_secs(20),
        max_output: 4096,
    };
    // Run on a thread of its own: the tests may run within a runtime already.
    let done = std::thread::scope(|s| {
        s.spawn(|| {
            tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .expect("runtime")
                .block_on(papote_process::run(&spec, limits))
        })
        .join()
        .expect("thread")
    })
    .expect("cmd runs");
    assert!(done.status.is_some_and(|s| s.success()), "{done:?}");
}

#[test]
fn a_new_file_in_new_folders_resolves_under_the_workspace() {
    let (_keep, folder) = workspace();
    let target = resolve(&folder, ".papote/qa/runs/r1/login.png", IMAGES).expect("resolves");
    let root = folder.canonicalize().expect("root");
    assert_eq!(target, root.join(".papote/qa/runs/r1/login.png"));
    assert!(!root.join(".papote").exists(), "nothing is created");
    assert_eq!(
        relative_text(&folder, &target).as_deref(),
        Some(".papote/qa/runs/r1/login.png")
    );
}

#[test]
fn an_existing_file_resolves_and_a_folder_is_refused() {
    let (_keep, folder) = workspace();
    std::fs::write(folder.join("a.png"), b"old").expect("file");
    std::fs::create_dir(folder.join("d.png")).expect("folder");
    assert!(resolve(&folder, "a.png", IMAGES).is_ok());
    let why = resolve(&folder, "d.png", IMAGES).expect_err("a folder");
    assert!(why.contains("is a folder"), "{why}");
}

#[test]
fn the_form_is_checked_first() {
    let (_keep, folder) = workspace();
    for rel in ["../x.png", "/x.png", "", "x.txt"] {
        assert!(resolve(&folder, rel, IMAGES).is_err(), "{rel}");
    }
}

#[test]
fn a_link_to_a_folder_outside_is_refused_for_the_folder_and_for_what_is_under_it() {
    let (keep, folder) = workspace();
    let outside = keep.path().join("outside");
    std::fs::create_dir(&outside).expect("outside folder");
    link(&folder.join("out"), &outside);
    for rel in ["out/x.png", "out/new/deeper/x.png"] {
        let why = resolve(&folder, rel, IMAGES).expect_err(rel);
        assert!(why.contains("outside the workspace"), "{rel}: {why}");
    }
}

#[test]
fn a_link_to_a_folder_inside_is_followed() {
    let (_keep, folder) = workspace();
    std::fs::create_dir(folder.join("real")).expect("folder");
    link(&folder.join("alias"), &folder.join("real"));
    let target = resolve(&folder, "alias/x.png", IMAGES).expect("inside");
    assert_eq!(
        target,
        folder
            .canonicalize()
            .expect("root")
            .join("real")
            .join("x.png")
    );
}

#[test]
fn a_missing_workspace_folder_is_refused() {
    let (keep, _folder) = workspace();
    let why = resolve(&keep.path().join("gone"), "x.png", IMAGES).expect_err("no folder");
    assert!(why.contains("cannot be read"), "{why}");
}
