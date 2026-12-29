use super::*;
use crate::workspace_target::tests::{link, workspace};
use papote_core::plugin::browser::BROWSER_SCREENSHOT;
use serde_json::json;

fn request(params: serde_json::Value) -> BrowserRequest {
    BrowserRequest::parse(BROWSER_SCREENSHOT, &params).expect("a screenshot request")
}

fn shot(path: &Path, mime: &str) -> Screenshot {
    serde_json::from_value(json!({
        "url": "http://localhost/", "title": "t", "of": "viewport", "mimeType": mime,
        "data": "", "width": 1, "height": 1, "bytes": 3, "scale": 1.0, "cut": false,
        "path": path.to_string_lossy(),
    }))
    .expect("a screenshot answer")
}

fn planned(folder: &Path, save_to: &str) -> Plan {
    plan(
        Some(folder.to_owned()),
        &request(json!({ "saveTo": save_to })),
    )
    .expect("allowed")
    .expect("a plan")
}

#[test]
fn nothing_is_planned_without_save_to_or_for_another_request() {
    let (_keep, folder) = workspace();
    assert_eq!(plan(Some(folder.clone()), &request(json!({}))), Ok(None));
    assert_eq!(plan(Some(folder), &BrowserRequest::Status), Ok(None));
}

#[test]
fn a_workspace_without_a_folder_refuses_save_to() {
    let why = plan(None, &request(json!({ "saveTo": "a.png" }))).expect_err("no folder");
    assert_eq!(why.0, REFUSED);
    assert!(
        why.1.contains("needs a workspace with a folder"),
        "{}",
        why.1
    );
}

#[test]
fn a_path_whose_parent_leads_outside_is_refused_before_the_shot() {
    let (keep, folder) = workspace();
    let outside = keep.path().join("outside");
    std::fs::create_dir(&outside).expect("outside folder");
    link(&folder.join("out"), &outside);
    let why = plan(
        Some(folder.clone()),
        &request(json!({ "saveTo": "out/sub/x.png" })),
    )
    .expect_err("escapes");
    assert_eq!(why.0, REFUSED);
    assert!(why.1.contains("outside the workspace"), "{}", why.1);
    assert!(!outside.join("sub").exists(), "nothing was written outside");
}

#[tokio::test]
async fn the_image_is_copied_whole_into_new_folders_and_replaces_an_old_file() {
    let (keep, folder) = workspace();
    let source = keep.path().join("shot-1.png");
    std::fs::write(&source, b"new image").expect("source");
    let rel = ".papote/qa/runs/r1/login-error.png";

    for content in [b"new image".as_slice(), b"new image"] {
        let mut answer = shot(&source, "image/png");
        save(planned(&folder, rel), &mut answer)
            .await
            .expect("saved");
        assert_eq!(answer.saved_to.as_deref(), Some(rel));
        assert_eq!(std::fs::read(folder.join(rel)).expect("file"), content);
        // The data-folder copy stays as the answer's `path`.
        assert!(source.exists());
    }
    let left: Vec<_> = std::fs::read_dir(folder.join(".papote/qa/runs/r1"))
        .expect("folder")
        .map(|e| e.expect("entry").file_name())
        .collect();
    assert_eq!(left.len(), 1, "no temporary file stays: {left:?}");

    std::fs::write(&source, b"second").expect("source");
    let mut answer = shot(&source, "image/png");
    save(planned(&folder, rel), &mut answer)
        .await
        .expect("replaced");
    assert_eq!(std::fs::read(folder.join(rel)).expect("file"), b"second");
}

#[tokio::test]
async fn a_jpeg_is_saved_under_a_jpeg_name() {
    let (keep, folder) = workspace();
    let source = keep.path().join("shot-1.jpg");
    std::fs::write(&source, b"jpeg").expect("source");
    let mut answer = shot(&source, "image/jpeg");
    save(planned(&folder, "a.jpeg"), &mut answer)
        .await
        .expect("a JPEG named .jpeg");
    assert_eq!(answer.saved_to.as_deref(), Some("a.jpeg"));
    assert_eq!(std::fs::read(folder.join("a.jpeg")).expect("file"), b"jpeg");
}

#[cfg(unix)]
fn file_symlink(to: &Path, at: &Path) -> std::io::Result<()> {
    std::os::unix::fs::symlink(to, at)
}

#[cfg(windows)]
fn file_symlink(to: &Path, at: &Path) -> std::io::Result<()> {
    std::os::windows::fs::symlink_file(to, at)
}

#[tokio::test]
async fn a_link_at_the_temporary_name_is_not_followed() {
    const SECRET: &[u8] = b"the person's own file";
    for case in ["a hard link", "a symlink", "a folder link"] {
        let (keep, folder) = workspace();
        let source = keep.path().join("shot-1.png");
        std::fs::write(&source, b"png").expect("source");
        let secret = keep.path().join("secret.txt");
        std::fs::write(&secret, SECRET).expect("the person's file");
        std::fs::create_dir(folder.join("shots")).expect("folder");
        let temp = folder
            .join("shots")
            .join(format!(".x.png.{}.tmp", std::process::id()));
        let outside = keep.path().join("outside");
        std::fs::create_dir(&outside).expect("the person's folder");
        let planted = match case {
            "a hard link" => std::fs::hard_link(&secret, &temp),
            "a symlink" => file_symlink(&secret, &temp),
            _ => {
                link(&temp, &outside);
                Ok(())
            }
        };
        match planted {
            Ok(()) => {}
            // ERROR_PRIVILEGE_NOT_HELD: a symlink needs Developer Mode or an elevated process.
            Err(e) if cfg!(windows) && e.raw_os_error() == Some(1314) => {
                println!("skipped: a symlink at the temporary name: {e}");
                continue;
            }
            Err(e) => panic!("a link at {}: {e}", temp.display()),
        }
        let mut answer = shot(&source, "image/png");
        save(planned(&folder, "shots/x.png"), &mut answer)
            .await
            .expect("saved");
        assert_eq!(std::fs::read(&secret).expect("kept"), SECRET, "{case}");
        let made = std::fs::read_dir(&outside).expect("outside").count();
        assert_eq!(made, 0, "{case}: nothing is made outside");
        assert_eq!(
            std::fs::read(folder.join("shots/x.png")).expect("saved"),
            b"png"
        );
        assert!(
            std::fs::symlink_metadata(&temp).is_err(),
            "{case}: no temporary stays"
        );
    }
}

#[tokio::test]
async fn a_link_put_in_the_way_after_the_plan_is_refused() {
    let (keep, folder) = workspace();
    let source = keep.path().join("shot-1.png");
    std::fs::write(&source, b"png").expect("source");
    let outside = keep.path().join("outside");
    std::fs::create_dir(&outside).expect("outside folder");
    let plan = planned(&folder, "late/x.png");
    link(&folder.join("late"), &outside);
    let mut answer = shot(&source, "image/png");
    let why = save(plan, &mut answer).await.expect_err("swapped");
    assert!(why.1.contains("changed on the way"), "{}", why.1);
    assert!(!outside.join("x.png").exists());
}
