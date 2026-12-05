//! [`Broker::host_folder`]: a program's `cwd` is a folder, an `env` folder is one or may be
//! made, and both stay inside the grant once links are followed.

// A broken test setup panics: that is a failing test.
#![allow(clippy::unwrap_used)]

use super::*;
use crate::broker::tests::{broker, host_path};
use papote_core::plugin::sandbox::Preopen;
use std::sync::Arc;

/// Makes `link` a junction to `target`, as the person may (`mklink /J` needs no privilege).
#[cfg(windows)]
async fn link_to(link: &Path, target: &Path) {
    let spec = papote_process::Spec::new("cmd")
        .args(["/c", "mklink", "/J"])
        .arg(link)
        .arg(target);
    let status = papote_process::spawn(&spec).unwrap().wait().await.unwrap();
    assert!(status.success(), "mklink /J failed");
}

/// Makes `link` a symbolic link to `target`, as a component may inside a read-write root.
#[cfg(unix)]
async fn link_to(link: &Path, target: &Path) {
    std::os::unix::fs::symlink(target, link).unwrap();
}

/// A workspace pre-opened as `/workspace` (read-write), with `src/` and `notes.txt` in it, and
/// a folder `outside` beside it.
fn lab() -> (tempfile::TempDir, Arc<Broker>) {
    let lab = tempfile::tempdir().unwrap();
    let ws = lab.path().join("ws");
    std::fs::create_dir_all(ws.join("src")).unwrap();
    std::fs::create_dir_all(lab.path().join("outside")).unwrap();
    std::fs::write(ws.join("notes.txt"), "x").unwrap();
    let (b, _) = broker(vec![Preopen {
        host: ws,
        guest: "/workspace".into(),
        access: Access::ReadWrite,
    }]);
    (lab, b)
}

#[tokio::test]
async fn a_folder_of_the_grant_is_its_host_folder() {
    let (lab, b) = lab();
    let ws = lab.path().join("ws");
    for need in [Folder::Existing, Folder::MayBeMade] {
        let src = b.host_folder("/workspace/src", Access::Read, need).await;
        assert_eq!(src, Some(ws.join("src")));
        let root = b.host_folder("/workspace", Access::Read, need).await;
        assert_eq!(root, Some(ws.clone()));
    }
}

#[tokio::test]
async fn a_file_is_no_folder_and_a_missing_one_may_only_be_made() {
    let (lab, b) = lab();
    let ws = lab.path().join("ws");
    for need in [Folder::Existing, Folder::MayBeMade] {
        let file = b
            .host_folder("/workspace/notes.txt", Access::Read, need)
            .await;
        assert_eq!(file, None, "{need:?}");
        let under = b
            .host_folder("/workspace/notes.txt/x", Access::Read, need)
            .await;
        assert_eq!(under, None, "{need:?}");
    }
    let cwd = b.host_folder("/workspace/gone", Access::Read, Folder::Existing);
    assert_eq!(cwd.await, None);
    let cache = b.host_folder("/workspace/src/cache/tool", Access::Read, Folder::MayBeMade);
    assert_eq!(cache.await, Some(ws.join("src").join("cache").join("tool")));
    // By the text alone, the file looked fine.
    assert!(host_path(&b, "/workspace/notes.txt", Access::Read).is_some());
}

#[tokio::test]
async fn a_link_out_of_the_grant_is_refused_and_one_inside_is_followed() {
    let (lab, b) = lab();
    let ws = lab.path().join("ws");
    link_to(&ws.join("out"), &lab.path().join("outside")).await;
    link_to(&ws.join("inner"), &ws.join("src")).await;
    for need in [Folder::Existing, Folder::MayBeMade] {
        let out = b.host_folder("/workspace/out", Access::Read, need).await;
        assert_eq!(out, None, "{need:?}");
        let made = b
            .host_folder("/workspace/out/new", Access::Read, need)
            .await;
        assert_eq!(made, None, "{need:?}");
        let inner = b.host_folder("/workspace/inner", Access::Read, need).await;
        assert_eq!(inner, Some(ws.join("src")), "{need:?}");
    }
}

#[tokio::test]
async fn a_dangling_link_is_refused_even_where_a_folder_may_be_made() {
    let (lab, b) = lab();
    let ws = lab.path().join("ws");
    let target = lab.path().join("outside").join("not-yet");
    link_to(&ws.join("later"), &target).await;
    let made = b.host_folder("/workspace/later", Access::Read, Folder::MayBeMade);
    assert_eq!(made.await, None);
}
