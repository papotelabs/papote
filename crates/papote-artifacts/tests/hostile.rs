//! Hostile tests of `papote-publish` on real repositories in temp folders: refused inputs
//! leave the repository as it was, tampered metadata is never fed to the updater, and
//! selectors and exports cannot reach further than they say. Keys are throwaway Ed25519 keys
//! made here, outside the repository.

// Test helpers panic on a broken setup: that is a failing test, as an unwrap in a #[test] is.
#![allow(clippy::unwrap_used, clippy::expect_used)]

// Shared with the other test files; this one uses no plugin zip helper.
#[allow(dead_code)]
mod common;

use common::{feed, installer, make_key, one_key_for_all, tauri_sig};
use papote_artifacts::image::{DEFAULT_REFERENCE, Digest, parse_platform_arg};
use papote_artifacts::ops;
use papote_artifacts::ops_image::{NewImage, add_image, verify_image};
use papote_artifacts::record::{ApiRange, Channel};
use papote_artifacts::repo::{Keys, Repo};
use std::path::{Path, PathBuf};
use tempfile::TempDir;

const BASE: &str = "https://releases.example.test/repo";

/// A new repository with one key for every role, its keys, and a build folder.
struct Setup {
    tmp: TempDir,
    repo: Repo,
    keys: Keys,
}

impl Setup {
    async fn new() -> Setup {
        let tmp = tempfile::tempdir().unwrap();
        let key = make_key(tmp.path(), "all");
        let repo = Repo::at(&tmp.path().join("repo")).unwrap();
        ops::init(&repo, &one_key_for_all(&key)).await.unwrap();
        let keys = Keys::read(&repo, std::slice::from_ref(&key)).await.unwrap();
        std::fs::create_dir_all(tmp.path().join("build")).unwrap();
        Setup { tmp, repo, keys }
    }

    fn build(&self) -> PathBuf {
        self.tmp.path().join("build")
    }

    async fn release(&self, file: &str, channel: Channel) {
        let path = installer(&self.build(), file, &tauri_sig(file));
        ops::add_release(&self.repo, &self.keys, &path, channel, None)
            .await
            .unwrap();
    }

    /// Every file under the repository folder with its content, to prove nothing changed.
    fn snapshot(&self) -> Vec<(PathBuf, Vec<u8>)> {
        fn walk(dir: &Path, out: &mut Vec<(PathBuf, Vec<u8>)>) {
            let Ok(entries) = std::fs::read_dir(dir) else {
                return;
            };
            for e in entries {
                let p = e.unwrap().path();
                if p.is_dir() {
                    walk(&p, out);
                } else {
                    out.push((p.clone(), std::fs::read(&p).unwrap()));
                }
            }
        }
        let mut out = Vec::new();
        walk(self.repo.dir(), &mut out);
        out.sort();
        out
    }
}

#[tokio::test]
async fn signing_without_the_targets_key_writes_nothing() {
    let s = Setup::new().await;
    let stranger = make_key(s.tmp.path(), "stranger");
    let wrong = Keys::read(&s.repo, &[stranger]).await.unwrap();
    let path = installer(
        &s.build(),
        "Papote_1.0.0_x64-setup.exe",
        &tauri_sig("Papote_1.0.0_x64-setup.exe"),
    );
    let before = s.snapshot();
    assert!(
        ops::add_release(&s.repo, &wrong, &path, Channel::Stable, None)
            .await
            .is_err()
    );
    assert!(ops::refresh(&s.repo, &wrong).await.is_err());
    assert_eq!(s.snapshot(), before, "a failed signature left files behind");
}

#[tokio::test]
async fn tampered_metadata_is_never_turned_into_a_feed() {
    let s = Setup::new().await;
    s.release("Papote_1.0.0_x64-setup.exe", Channel::Stable)
        .await;
    let targets = s.repo.metadata_dir().join("targets.json");
    let text = std::fs::read_to_string(&targets).unwrap();
    assert!(text.contains("\"stable\""));
    // Someone moves the release to beta by hand, without the key.
    std::fs::write(&targets, text.replace("\"stable\"", "\"beta\"")).unwrap();
    assert!(
        ops::write_feeds(&s.repo, Some(BASE), None).await.is_err(),
        "a feed was written from metadata whose signature no longer holds"
    );
    assert!(feed(&s.repo, Channel::Stable).is_none());
    assert!(feed(&s.repo, Channel::Beta).is_none());
}

#[tokio::test]
async fn a_feed_never_names_a_beta_on_stable_whatever_the_order_of_publishing() {
    let s = Setup::new().await;
    s.release("Papote_0.5.0-beta.1_x64-setup.exe", Channel::Beta)
        .await;
    s.release("Papote_0.4.0_x64-setup.exe", Channel::Stable)
        .await;
    s.release("Papote_0.6.0-beta.1_x64-setup.exe", Channel::Beta)
        .await;
    ops::write_feeds(&s.repo, Some(BASE), None).await.unwrap();
    let stable = feed(&s.repo, Channel::Stable).unwrap();
    assert_eq!(stable["version"], "0.4.0");
    let url = stable["platforms"]["windows-x86_64"]["url"]
        .as_str()
        .unwrap();
    assert!(url.contains("/0.4.0/"), "{url}");
    assert_eq!(
        feed(&s.repo, Channel::Beta).unwrap()["version"],
        "0.6.0-beta.1"
    );
}

#[tokio::test]
async fn yanking_the_newest_falls_back_and_the_feed_is_rewritten() {
    let s = Setup::new().await;
    s.release("Papote_1.0.0_x64-setup.exe", Channel::Stable)
        .await;
    s.release("Papote_1.1.0_x64-setup.exe", Channel::Stable)
        .await;
    ops::write_feeds(&s.repo, Some(BASE), None).await.unwrap();
    assert_eq!(feed(&s.repo, Channel::Stable).unwrap()["version"], "1.1.0");
    ops::yank(&s.repo, &s.keys, "papote/1.1.0").await.unwrap();
    ops::write_feeds(&s.repo, Some(BASE), None).await.unwrap();
    assert_eq!(feed(&s.repo, Channel::Stable).unwrap()["version"], "1.0.0");
    assert_eq!(feed(&s.repo, Channel::Beta).unwrap()["version"], "1.0.0");
}

#[tokio::test]
async fn an_empty_signature_never_reaches_a_feed() {
    let s = Setup::new().await;
    let path = installer(&s.build(), "Papote_1.0.0_x64-setup.exe", "\n");
    let added = ops::add_release(&s.repo, &s.keys, &path, Channel::Stable, None).await;
    // Refused when adding, or refused when feeding: never a feed with a blank signature.
    let fed = ops::write_feeds(&s.repo, Some(BASE), None).await;
    assert!(added.is_err() || fed.is_err());
    assert!(feed(&s.repo, Channel::Stable).is_none());
}

#[tokio::test]
async fn an_empty_signature_is_refused_when_adding() {
    let s = Setup::new().await;
    let before = s.snapshot();
    for sig in [
        "",
        "SIG-Papote_1.0.0_x64-setup.exe",
        "untrusted comment: x\n",
    ] {
        let path = installer(&s.build(), "Papote_1.0.0_x64-setup.exe", sig);
        assert!(
            ops::add_release(&s.repo, &s.keys, &path, Channel::Stable, None)
                .await
                .is_err(),
            "{sig:?} was accepted as a signature"
        );
    }
    assert_eq!(s.snapshot(), before, "a refused add changed the repository");
}

#[tokio::test]
async fn empty_or_unknown_selectors_change_nothing() {
    let s = Setup::new().await;
    s.release("Papote_1.0.0_x64-setup.exe", Channel::Beta).await;
    let before = s.snapshot();
    for selector in [
        "",
        "/",
        "papote/1.0",
        "papote/1.0.0-",
        "papote/1.0.0/nothing.exe",
    ] {
        assert!(
            ops::yank(&s.repo, &s.keys, selector).await.is_err(),
            "yank {selector:?}"
        );
        assert!(
            ops::promote(&s.repo, &s.keys, selector, Channel::Stable)
                .await
                .is_err(),
            "promote {selector:?}"
        );
    }
    assert_eq!(s.snapshot(), before);
}

#[tokio::test]
async fn a_selector_wider_than_a_version_is_refused() {
    let s = Setup::new().await;
    s.release("Papote_1.0.0_x64-setup.exe", Channel::Stable)
        .await;
    s.release("Papote_1.1.0_x64-setup.exe", Channel::Stable)
        .await;
    let before = s.snapshot();
    for wide in ["papote", "papote/", "plugins", "plugins/wiki"] {
        assert!(ops::yank(&s.repo, &s.keys, wide).await.is_err(), "{wide:?}");
        assert!(
            ops::promote(&s.repo, &s.keys, wide, Channel::Beta)
                .await
                .is_err(),
            "{wide:?}"
        );
    }
    assert_eq!(s.snapshot(), before);
}

#[tokio::test]
async fn a_key_reached_through_dot_dot_inside_the_repository_is_refused() {
    let s = Setup::new().await;
    let inside = make_key(s.repo.dir(), "leak");
    let sneaky = s
        .tmp
        .path()
        .join("build")
        .join("..")
        .join("repo")
        .join("leak.der");
    assert!(sneaky.is_file());
    let err = Keys::read(&s.repo, &[sneaky]).await.err().unwrap();
    assert!(err.to_string().contains("inside the repository"), "{err}");
    let _ = std::fs::remove_file(inside);
}

#[tokio::test]
async fn an_export_cannot_land_inside_the_repository_or_on_files() {
    let s = Setup::new().await;
    s.release("Papote_1.0.0_x64-setup.exe", Channel::Stable)
        .await;
    let inside = s.repo.dir().join("export");
    assert!(
        ops::export(&s.repo, &inside, Channel::Stable, false)
            .await
            .is_err()
    );
    assert!(
        ops::export(&s.repo, s.repo.dir(), Channel::Stable, false)
            .await
            .is_err()
    );
    let via_dots = s.build().join("..").join("repo").join("x");
    assert!(
        ops::export(&s.repo, &via_dots, Channel::Stable, false)
            .await
            .is_err(),
        "an export reached the repository through .."
    );
    let full = s.tmp.path().join("full");
    std::fs::create_dir_all(&full).unwrap();
    std::fs::write(full.join("keep.txt"), "mine").unwrap();
    assert!(
        ops::export(&s.repo, &full, Channel::Stable, false)
            .await
            .is_err()
    );
    assert_eq!(
        std::fs::read_to_string(full.join("keep.txt")).unwrap(),
        "mine"
    );
}

#[cfg(windows)]
#[tokio::test]
async fn an_export_cannot_land_inside_the_repository_by_changing_case() {
    let s = Setup::new().await;
    let shouted = PathBuf::from(s.repo.dir().to_string_lossy().to_uppercase()).join("x");
    assert!(
        ops::export(&s.repo, &shouted, Channel::Stable, false)
            .await
            .is_err()
    );
}

#[tokio::test]
async fn the_same_file_cannot_be_published_twice_even_on_another_channel() {
    let s = Setup::new().await;
    s.release("Papote_1.0.0_x64-setup.exe", Channel::Beta).await;
    let path = s.build().join("Papote_1.0.0_x64-setup.exe");
    std::fs::write(&path, "a different installer, same name").unwrap();
    let before = s.snapshot();
    assert!(
        ops::add_release(&s.repo, &s.keys, &path, Channel::Stable, None)
            .await
            .is_err()
    );
    assert_eq!(s.snapshot(), before, "an immutable file was overwritten");
}

const INDEX: &str = "sha256:1111111111111111111111111111111111111111111111111111111111111111";
const OTHER: &str = "sha256:4444444444444444444444444444444444444444444444444444444444444444";

fn image(version: &str, digest: &str) -> NewImage {
    NewImage {
        reference: DEFAULT_REFERENCE.into(),
        digest: Digest::parse(digest).unwrap(),
        platforms: vec![
            parse_platform_arg("linux/amd64").unwrap(),
            parse_platform_arg("linux/arm64").unwrap(),
        ],
        version: version.into(),
        channel: Channel::Beta,
        api: ApiRange::exactly(1),
    }
}

#[tokio::test]
async fn refused_image_inputs_leave_the_repository_untouched() {
    let s = Setup::new().await;
    let before = s.snapshot();
    for version in [
        "../1.0.0", "1.0.0/..", "1.0", "v1.0.0", "", "1.0.0/x", "..", "1.0.0 ",
    ] {
        let r = add_image(&s.repo, &s.keys, image(version, INDEX)).await;
        assert!(r.is_err(), "{version:?} was recorded");
    }
    let mut tagged = image("1.0.0", INDEX);
    tagged.reference = "ghcr.io/papotelabs/papote-server:latest".into();
    let mut bare = image("1.0.0", INDEX);
    bare.platforms.clear();
    let mut twice = image("1.0.0", INDEX);
    twice
        .platforms
        .push(parse_platform_arg("linux/amd64").unwrap());
    for bad in [tagged, bare, twice] {
        assert!(add_image(&s.repo, &s.keys, bad).await.is_err());
    }
    assert_eq!(
        s.snapshot(),
        before,
        "a refused image changed the repository"
    );
}

#[tokio::test]
async fn a_recorded_digest_never_changes() {
    let s = Setup::new().await;
    add_image(&s.repo, &s.keys, image("1.0.0", INDEX))
        .await
        .unwrap();
    let before = s.snapshot();
    let err = add_image(&s.repo, &s.keys, image("1.0.0", OTHER))
        .await
        .err()
        .unwrap();
    assert!(err.to_string().contains(INDEX), "{err}");
    let mut promoted = image("1.0.0", INDEX);
    promoted.channel = Channel::Stable;
    let mut fewer = image("1.0.0", INDEX);
    fewer.platforms.pop();
    let mut elsewhere = image("1.0.0", INDEX);
    elsewhere.reference = "ghcr.io/someone/papote-server".into();
    for other in [promoted, fewer, elsewhere] {
        assert!(add_image(&s.repo, &s.keys, other).await.is_err());
    }
    // Even a yanked version keeps its digest: yanking is not a way to republish.
    ops::yank(&s.repo, &s.keys, "papote-server/1.0.0")
        .await
        .unwrap();
    assert!(
        add_image(&s.repo, &s.keys, image("1.0.0", OTHER))
            .await
            .is_err()
    );
    assert_ne!(s.snapshot(), before);
}

#[tokio::test]
async fn a_tampered_or_untrusted_image_record_is_never_read() {
    let s = Setup::new().await;
    add_image(&s.repo, &s.keys, image("1.0.0", INDEX))
        .await
        .unwrap();
    let trusted = std::fs::read(s.repo.root_path()).unwrap();
    let state = s.tmp.path().join("state");
    let file = s.repo.target_file("papote-server/1.0.0/image.json");
    let text = std::fs::read_to_string(&file).unwrap();
    // Someone swaps the digest on the host, without the key.
    std::fs::write(&file, text.replace(INDEX, OTHER)).unwrap();
    assert!(
        verify_image(&s.repo, &trusted, &state, "1.0.0")
            .await
            .is_err()
    );
    assert!(
        add_image(&s.repo, &s.keys, image("1.0.0", OTHER))
            .await
            .is_err(),
        "a tampered record was taken as the recorded one"
    );
    std::fs::write(&file, &text).unwrap();
    assert!(
        verify_image(&s.repo, &trusted, &state, "1.0.0")
            .await
            .is_ok()
    );

    // A copy signed by someone else is refused by the operator's root.
    let other = Setup::new().await;
    add_image(&other.repo, &other.keys, image("1.0.0", OTHER))
        .await
        .unwrap();
    assert!(
        verify_image(&other.repo, &trusted, &state, "1.0.0")
            .await
            .is_err()
    );
    for bad in ["../1.0.0", "1.0", ""] {
        assert!(
            verify_image(&s.repo, &trusted, &state, bad).await.is_err(),
            "{bad:?}"
        );
    }
}

#[tokio::test]
async fn image_selectors_reach_one_version_only() {
    let s = Setup::new().await;
    add_image(&s.repo, &s.keys, image("1.0.0", INDEX))
        .await
        .unwrap();
    add_image(&s.repo, &s.keys, image("1.0.0-beta.1", OTHER))
        .await
        .unwrap();
    for wide in [
        "papote-server",
        "papote-server/",
        "papote-server/1.0",
        "papote-server/1.0.0/other.json",
        "papote-server/../papote/1.0.0",
    ] {
        assert!(ops::yank(&s.repo, &s.keys, wide).await.is_err(), "{wide:?}");
    }
    let yanked = ops::yank(&s.repo, &s.keys, "papote-server/1.0.0")
        .await
        .unwrap();
    assert_eq!(yanked, vec!["papote-server/1.0.0/image.json"]);
}
