//! A pre-open whose path came to lead elsewhere while the runner runs. On Unix a component can
//! do it to a grant nested in a read-write one: rename the folder above the nested grant, then
//! leave a relative symbolic link in its place. The runner's helpers reach a pre-open by its
//! path, so they check that it is still the folder opened at start. The test makes the swap
//! itself (a junction on Windows, where nothing holds the folders here).

use super::*;
use crate::broker::tests::{broker_in, link_to};
use crate::run_folder::Folder;

fn remove(p: &Path) -> Result<(), Failure> {
    std::fs::remove_file(p).map_err(|e| Failure::Failed(e.to_string()))
}

#[tokio::test]
async fn a_pre_open_swapped_for_a_link_is_not_followed() {
    let dir = tempfile::tempdir().unwrap();
    let projects = dir.path().join("projects");
    let acme = projects.join("acme");
    let outside = dir.path().join("outside");
    for folder in [acme.join("src"), outside.join("src")] {
        std::fs::create_dir_all(folder).unwrap();
    }
    std::fs::write(acme.join("a.txt"), "alpha").unwrap();
    std::fs::write(outside.join(".bashrc"), "the person's").unwrap();
    let (b, captured) = broker_in(
        vec![
            Preopen {
                host: projects.clone(),
                guest: "/roots/projects".into(),
                access: Access::ReadWrite,
            },
            Preopen {
                host: acme.clone(),
                guest: "/workspace".into(),
                access: Access::ReadWrite,
            },
        ],
        dir.path().join("app"),
    );
    let token = calls::trash_with(&b, "/workspace/a.txt".into(), remove)
        .await
        .unwrap()
        .expect("an undo copy of a small file");

    std::fs::rename(&acme, projects.join("moved")).unwrap();
    link_to(&acme, &outside).await;

    let r = calls::trash_with(&b, "/workspace/.bashrc".into(), remove).await;
    assert!(matches!(r, Err(Failure::NotGranted(_))), "{r:?}");
    assert!(
        outside.join(".bashrc").exists(),
        "trashed outside the grant"
    );
    let r = calls::restore_token(&b, token).await;
    assert!(matches!(r, Err(Failure::NotGranted(_))), "{r:?}");
    assert!(
        !outside.join("a.txt").exists(),
        "restored outside the grant"
    );
    for need in [Folder::Existing, Folder::MayBeMade] {
        let found = b
            .host_folder("/workspace/src", Access::ReadWrite, need)
            .await;
        assert_eq!(found, None, "a run's folder outside the grant");
    }
    // The grant above it is still the folder opened, and still works.
    std::fs::write(projects.join("moved/b.txt"), "beta").unwrap();
    let r = calls::trash_with(&b, "/roots/projects/moved/b.txt".into(), remove).await;
    assert!(r.is_ok(), "{r:?}");
    b.flush_files();
    assert!(
        captured
            .lines()
            .iter()
            .any(|l| l.contains("no longer the folder opened")),
        "{:?}",
        captured.lines()
    );
}
