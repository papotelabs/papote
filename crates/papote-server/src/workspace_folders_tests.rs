// Test helpers panic on a broken setup: that is a failing test.
#![allow(clippy::unwrap_used)]

use super::*;
use papote_core::general::GeneralSettings;

fn folders(root: &Path, git: GitSearch) -> DiskWorkspaceFolders {
    let general = General::in_memory(
        GeneralSettings {
            new_workspaces_folder: Some(root.display().to_string()),
            ..Default::default()
        },
        None,
    );
    DiskWorkspaceFolders::new(Arc::new(general), git)
}

fn text(p: &Path) -> String {
    p.display().to_string()
}

#[tokio::test]
async fn the_root_is_the_setting_and_a_new_folder_is_made_under_it() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().join("Papote");
    let f = folders(&root, GitSearch::default());
    assert_eq!(f.root().await, Some(text(&root)));

    let target = root.join("diet-plan");
    let made = f
        .make(&FolderPlan::New {
            path: text(&target),
        })
        .await
        .unwrap();
    assert_eq!(made.cleanup, Cleanup::Remove);
    assert!(target.is_dir());
    f.discard(&made).await;
    assert!(!target.exists());
}

#[tokio::test]
async fn an_existing_folder_must_be_empty_and_is_only_emptied_on_discard() {
    let tmp = tempfile::tempdir().unwrap();
    let f = folders(tmp.path(), GitSearch::default());
    let target = tmp.path().join("x");
    std::fs::create_dir(&target).unwrap();
    let made = f
        .make(&FolderPlan::New {
            path: text(&target),
        })
        .await
        .unwrap();
    assert_eq!(made.cleanup, Cleanup::Empty);
    std::fs::write(target.join("a.txt"), "a").unwrap();
    std::fs::create_dir(target.join("sub")).unwrap();
    f.discard(&made).await;
    assert!(target.is_dir());
    assert_eq!(std::fs::read_dir(&target).unwrap().count(), 0);

    std::fs::write(target.join("kept.txt"), "mine").unwrap();
    for plan in [
        FolderPlan::New {
            path: text(&target),
        },
        FolderPlan::Clone {
            url: "https://h/r".into(),
            path: text(&target),
        },
    ] {
        let err = f.make(&plan).await.unwrap_err();
        assert!(err.to_string().contains("not empty"), "{err}");
    }
    assert!(target.join("kept.txt").is_file(), "never touched");
}

#[tokio::test]
async fn open_checks_an_existing_folder_and_keeps_it() {
    let tmp = tempfile::tempdir().unwrap();
    let f = folders(tmp.path(), GitSearch::default());
    let made = f
        .make(&FolderPlan::Open {
            path: text(tmp.path()),
        })
        .await
        .unwrap();
    assert_eq!(made.cleanup, Cleanup::Keep);
    f.discard(&made).await;
    assert!(tmp.path().is_dir());
    let gone = text(&tmp.path().join("gone"));
    let err = f.make(&FolderPlan::Open { path: gone }).await.unwrap_err();
    assert!(matches!(err, FolderError::Refused(_)), "{err:?}");
}

#[tokio::test]
async fn a_clone_without_git_says_so_and_makes_nothing() {
    let tmp = tempfile::tempdir().unwrap();
    let f = folders(tmp.path(), GitSearch::Path(OsString::new()));
    let target = tmp.path().join("r");
    let err = f
        .make(&FolderPlan::Clone {
            url: "https://h/r".into(),
            path: text(&target),
        })
        .await
        .unwrap_err();
    assert_eq!(err, FolderError::GitMissing);
    assert!(!target.exists());
}

/// Only where git is installed: a clone that fails leaves no folder behind.
#[tokio::test]
async fn a_failed_clone_leaves_nothing_behind() {
    if git_clone::locate_git(std::env::var_os("PATH").as_ref()).is_none() {
        return;
    }
    let tmp = tempfile::tempdir().unwrap();
    let f = folders(tmp.path(), GitSearch::ProcessPath);
    let target = tmp.path().join("nested").join("r");
    let err = f
        .make(&FolderPlan::Clone {
            url: "https://127.0.0.1:9/r.git".into(),
            path: text(&target),
        })
        .await
        .unwrap_err();
    assert!(matches!(err, FolderError::Failed(_)), "{err:?}");
    assert!(!target.exists());
}

/// A junction in the folder being cleared leads out of it: what is behind it stays as it is.
#[cfg(windows)]
#[test]
fn clearing_read_only_marks_does_not_follow_a_junction() {
    let tmp = tempfile::tempdir().unwrap();
    let outside = tmp.path().join("outside");
    let inside = tmp.path().join("inside");
    std::fs::create_dir_all(&outside).unwrap();
    std::fs::create_dir_all(&inside).unwrap();
    let kept = outside.join("kept.txt");
    let own = inside.join("own.txt");
    for file in [&kept, &own] {
        std::fs::write(file, "x").unwrap();
        let mut perms = std::fs::metadata(file).unwrap().permissions();
        perms.set_readonly(true);
        std::fs::set_permissions(file, perms).unwrap();
    }
    let made = std::process::Command::new("cmd")
        .args(["/d", "/c", "mklink", "/J"])
        .arg(inside.join("link"))
        .arg(&outside)
        .output()
        .unwrap();
    assert!(made.status.success(), "mklink /J failed");

    clear_read_only(&inside);

    assert!(!std::fs::metadata(&own).unwrap().permissions().readonly());
    assert!(std::fs::metadata(&kept).unwrap().permissions().readonly());
    // Leave nothing read-only for the temporary folder's cleanup.
    let mut perms = std::fs::metadata(&kept).unwrap().permissions();
    #[allow(clippy::permissions_set_readonly_false, reason = "Windows attribute")]
    perms.set_readonly(false);
    std::fs::set_permissions(&kept, perms).unwrap();
}
