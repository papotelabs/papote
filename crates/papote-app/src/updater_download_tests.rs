//! Hostile downloads, with a real [`Update`] from the updater's own check against a feed and an
//! installer served on `127.0.0.1`: a feed that offers a downgrade or points elsewhere, an
//! installer with a bad signature, cut short, announced huge, or answered with an error. None
//! is kept, and each leaves an error, never `downloading`. Nothing is installed: an install
//! would run what was downloaded.

use super::*;
use crate::download_guard;
use serde_json::json;
use tauri::test::{MockRuntime, mock_builder, mock_context, noop_assets};
use tauri_plugin_updater::UpdaterExt;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;

/// A minisign public key of the right form, not Papote's: no installer verifies against it.
const PUBKEY: &str = "dW50cnVzdGVkIGNvbW1lbnQ6IG1pbmlzaWduIHB1YmxpYyBrZXk6IDA4MDcwNjA1MDQwMzAyMDEKUldRQkFnTUVCUVlIQ0FjSEJ3Y0hCd2NIQndjSEJ3Y0hCd2NIQndjSEJ3Y0hCd2NIQndjSEJ3Y0gK";

/// A minisign signature of the right form, made by no key: it verifies nothing.
const SIGNATURE: &str = "dW50cnVzdGVkIGNvbW1lbnQ6IHNpZ25hdHVyZSBmcm9tIHRhdXJpIHNlY3JldCBrZXkKUlVRQkFnTUVCUVlIQ0FrSkNRa0pDUWtKQ1FrSkNRa0pDUWtKQ1FrSkNRa0pDUWtKQ1FrSkNRa0pDUWtKQ1FrSkNRa0pDUWtKQ1FrSkNRa0pDUWtKQ1FrSkNRa0pDUWtKQ1FrPQp0cnVzdGVkIGNvbW1lbnQ6IHRpbWVzdGFtcDowCWZpbGU6cGFwb3RlLmV4ZQl2ZXJzaW9uOjkuOS45CkF3TURBd01EQXdNREF3TURBd01EQXdNREF3TURBd01EQXdNREF3TURBd01EQXdNREF3TURBd01EQXdNREF3TURBd01EQXdNREF3TURBd01EQXdNREF3PT0K";

/// How the installer is answered.
#[derive(Clone, Copy)]
enum Installer {
    /// The whole body, with its length.
    Whole,
    /// A length of 1000 bytes, then 10 and the connection closed.
    CutShort,
    /// A length over [`download_guard::MAX_INSTALLER_BYTES`], then a few bytes.
    Huge,
    /// `500 Internal Server Error`.
    Fails,
    /// `302 Found` to `/elsewhere.exe` of the same server, which answers as [`Self::Whole`].
    Redirect,
}

/// Serves `/feed.json` (version `version`, the installer at `/installer.exe` of this server)
/// and the installer as `installer` says, on `127.0.0.1`; its address.
async fn serve(version: &'static str, installer: Installer) -> String {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    let url = format!("{base}/installer.exe");
    tokio::spawn(async move {
        while let Ok((mut stream, _)) = listener.accept().await {
            let url = url.clone();
            tokio::spawn(async move {
                let mut head = vec![0u8; 4096];
                let n = stream.read(&mut head).await.unwrap_or(0);
                let head = String::from_utf8_lossy(&head[..n]).to_string();
                let reply = answer(&head, version, &url, installer);
                let _ = stream.write_all(&reply).await;
                let _ = stream.shutdown().await;
            });
        }
    });
    base
}

fn answer(head: &str, version: &str, url: &str, installer: Installer) -> Vec<u8> {
    let ok = |length: u64, body: &[u8]| {
        let mut out =
            format!("HTTP/1.1 200 OK\r\nContent-Length: {length}\r\nConnection: close\r\n\r\n")
                .into_bytes();
        out.extend_from_slice(body);
        out
    };
    if head.starts_with("GET /feed.json") || head.contains("/latest.json ") {
        let platform = json!({ "url": url, "signature": SIGNATURE });
        let feed = json!({
            "version": version,
            "notes": "hostile",
            "pub_date": "2026-01-01T00:00:00Z",
            "platforms": {
                "windows-x86_64": platform, "linux-x86_64": platform,
                "darwin-aarch64": platform, "darwin-x86_64": platform,
            },
        })
        .to_string();
        return ok(feed.len() as u64, feed.as_bytes());
    }
    if head.starts_with("GET /elsewhere.exe") {
        return ok(5, b"MZ\x90\0\x03");
    }
    match installer {
        Installer::Whole => ok(5, b"MZ\x90\0\x03"),
        Installer::CutShort => ok(1000, b"MZ12345678"),
        Installer::Huge => ok(download_guard::MAX_INSTALLER_BYTES + 1, b"MZ"),
        Installer::Fails => {
            b"HTTP/1.1 500 Internal Server Error\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
                .to_vec()
        }
        Installer::Redirect => {
            let elsewhere = url.replace("/installer.exe", "/elsewhere.exe");
            format!(
                "HTTP/1.1 302 Found\r\nLocation: {elsewhere}\r\nContent-Length: 0\r\n\
                 Connection: close\r\n\r\n"
            )
            .into_bytes()
        }
    }
}

/// A mock app with the updater plugin, checking against the feed at `base`.
fn app() -> tauri::App<MockRuntime> {
    let mut context = mock_context(noop_assets());
    context
        .config_mut()
        .plugins
        .0
        .insert("updater".into(), json!({ "pubkey": PUBKEY }));
    mock_builder()
        .plugin(tauri_plugin_updater::Builder::new().build())
        .build(context)
        .unwrap()
}

/// What the feed at `base` offers, as the updater's check found it; a downgrade too when
/// `any_version`.
async fn checked(app: &tauri::App<MockRuntime>, base: &str, any_version: bool) -> Update {
    let mut builder = app
        .updater_builder()
        .endpoints(vec![format!("{base}/feed.json").parse().unwrap()])
        .unwrap();
    if any_version {
        builder = builder.version_comparator(|_, _| true);
    }
    builder
        .build()
        .unwrap()
        .check()
        .await
        .unwrap()
        .expect("an update offered")
}

/// Downloads `update` as the download command's task does, from the start of a download.
async fn download(u: &Updates, app: &tauri::App<MockRuntime>, update: Update) -> UpdateStatus {
    let unused = ReleaseSources::from(vec!["http://unused.invalid".to_string()]);
    let offered = accept(
        "0.1.0",
        &unused,
        &unused.repositories[0],
        &mut update.clone(),
    )
    .unwrap_or_else(|_| crate::update_state::fixtures::offered(&update.version));
    let generation = {
        let mut inner = u.lock();
        inner.offered = Some((update.clone(), offered.clone()));
        inner.machine = machine_in(Stage::Downloading);
        inner.generation
    };
    u.clone()
        .run_download(app.handle().clone(), update, offered, generation)
        .await;
    u.status()
}

fn error_of(status: &UpdateStatus) -> String {
    match &status.state {
        UpdateState::Error { message } => message.clone(),
        other => panic!("not an error: {other:?}"),
    }
}

#[tokio::test]
async fn an_installer_whose_signature_fails_is_not_kept() {
    let app = app();
    let base = serve("9.9.9", Installer::Whole).await;
    let update = checked(&app, &base, false).await;
    let dir = Dir::new("sig");
    let u = configured(&dir);
    let status = download(&u, &app, update).await;
    let message = error_of(&status);
    assert!(
        message.starts_with("Downloading Papote 9.9.9 failed: "),
        "{message}"
    );
    assert!(u.lock().installer.is_none(), "never kept");
    assert!(u.lock().download.is_none());
}

#[tokio::test]
async fn an_installer_cut_short_or_answered_with_an_error_is_not_kept() {
    for installer in [Installer::CutShort, Installer::Fails] {
        let app = app();
        let base = serve("9.9.9", installer).await;
        let update = checked(&app, &base, false).await;
        let dir = Dir::new("cut");
        let u = configured(&dir);
        let message = error_of(&download(&u, &app, update).await);
        assert!(message.contains("failed"), "{message}");
        assert!(u.lock().installer.is_none());
    }
}

#[tokio::test]
async fn an_installer_announced_over_the_cap_is_stopped() {
    let app = app();
    let base = serve("9.9.9", Installer::Huge).await;
    let update = checked(&app, &base, false).await;
    let dir = Dir::new("huge");
    let u = configured(&dir);
    let message = error_of(&download(&u, &app, update).await);
    assert!(
        message.starts_with("Downloading Papote 9.9.9 was stopped: "),
        "{message}"
    );
    assert!(u.lock().installer.is_none());
}

#[tokio::test]
async fn news_of_an_outdated_download_is_dropped() {
    let app = app();
    let base = serve("9.9.9", Installer::Whole).await;
    let update = checked(&app, &base, false).await;
    let dir = Dir::new("late");
    let u = configured(&dir);
    put(&u, Stage::Downloading);
    let before = bare(u.status());
    let offered = crate::update_state::fixtures::offered("9.9.9");
    let stale = u.lock().generation.wrapping_sub(1);
    u.clone()
        .run_download(app.handle().clone(), update, offered, stale)
        .await;
    assert_eq!(
        bare(u.status()),
        before,
        "a cancelled download's end changes nothing"
    );
}

#[tokio::test]
async fn a_feed_offering_a_downgrade_or_an_installer_elsewhere_is_refused() {
    let app = app();
    let base = serve("0.0.9", Installer::Whole).await;
    let downgrade = checked(&app, &base, true).await;
    let refused = accept(
        "0.1.0",
        &vec![BASE.to_string()].into(),
        BASE,
        &mut downgrade.clone(),
    );
    assert!(refused.is_err(), "{refused:?}");

    let base = serve("9.9.9", Installer::Whole).await;
    let update = checked(&app, &base, false).await;
    // The feed served over http from 127.0.0.1: not the release repository, not https.
    let refused = accept(
        "0.1.0",
        &vec![BASE.to_string()].into(),
        BASE,
        &mut update.clone(),
    )
    .expect_err("off the repository");
    assert!(refused.contains("refused"), "{refused}");

    // The download command vets the address again before any byte comes in.
    let dir = Dir::new("elsewhere");
    let u = configured(&dir);
    put(&u, Stage::Available);
    let offered = crate::update_state::fixtures::offered("9.9.9");
    u.lock().offered = Some((update, offered));
    let refused = u.download(app.handle()).expect_err("not https");
    assert!(refused.contains("not https"), "{refused}");
    assert!(u.lock().download.is_none(), "nothing started");
}

#[tokio::test]
async fn a_download_without_a_release_repository_is_refused() {
    let app = app();
    let base = serve("9.9.9", Installer::Whole).await;
    let update = checked(&app, &base, false).await;
    let dir = Dir::new("nobase");
    let u = updates(&dir, Err("no repository in this build".into()));
    let offered = crate::update_state::fixtures::offered("9.9.9");
    u.lock().offered = Some((update, offered));
    assert_eq!(
        u.download(app.handle()).err().as_deref(),
        Some("no repository in this build")
    );
}

#[test]
fn the_installer_is_ready_only_with_its_update_and_its_bytes() {
    let dir = Dir::new("ready");
    let u = configured(&dir);
    let mut inner = u.lock();
    assert!(inner.ready_installer().is_none());
    inner.installer = Some(Arc::new(vec![1, 2, 3]));
    assert!(
        inner.ready_installer().is_none(),
        "bytes without the update"
    );
}

/// What a check of the feed at `base` leaves.
async fn check_against(base: String, what: &str) -> UpdateStatus {
    let app = app();
    let dir = Dir::new(what);
    let u = updates(&dir, Ok(base));
    u.check(app.handle()).await
}

#[tokio::test]
async fn a_feed_off_the_release_repository_is_refused_by_the_check() {
    let base = serve("9.9.9", Installer::Whole).await;
    let status = check_against(base, "check-http").await;
    let message = error_of(&status);
    assert!(message.contains("refused"), "{message}");
}

#[tokio::test]
async fn a_feed_offering_an_older_version_is_up_to_date() {
    let base = serve("0.0.9", Installer::Whole).await;
    let status = check_against(base, "check-older").await;
    assert_eq!(status.state, UpdateState::Idle, "{status:?}");
    assert!(status.last_checked.is_some());
}

#[tokio::test]
async fn a_feed_that_cannot_be_reached_is_an_error() {
    // A port that was free a moment ago: nothing listens there.
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    drop(listener);
    let status = check_against(base, "check-down").await;
    let message = error_of(&status);
    assert!(
        message.starts_with("Checking for a Papote update failed"),
        "{message}"
    );
}

/// What a check of the feeds at `bases`, tried in order, leaves.
async fn check_mirrors(bases: Vec<String>, what: &str) -> UpdateStatus {
    let app = app();
    let dir = Dir::new(what);
    updates_flag_on(&dir.0);
    let (u, _) = Updates::new("0.1.0".into(), &dir.0, Ok(bases.into()), sidecar(), "main");
    u.check(app.handle()).await
}

/// An address where nothing listens.
async fn down() -> String {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    drop(listener);
    base
}

#[tokio::test]
async fn a_repository_down_or_refused_falls_through_to_the_next() {
    // "Up to date" from the last one: it was asked, and its answer decided.
    let up = serve("0.0.9", Installer::Whole).await;
    let status = check_mirrors(vec![down().await, up.clone()], "mirror-down").await;
    assert_eq!(status.state, UpdateState::Idle, "{status:?}");

    // An offer refused (an http installer) is passed over too.
    let refused = serve("9.9.9", Installer::Whole).await;
    let status = check_mirrors(vec![refused, up], "mirror-refused").await;
    assert_eq!(status.state, UpdateState::Idle, "{status:?}");
}

#[tokio::test]
async fn when_every_repository_fails_the_first_error_is_said() {
    let refused = serve("9.9.9", Installer::Whole).await;
    let status = check_mirrors(vec![refused, down().await], "mirror-all").await;
    let message = error_of(&status);
    assert!(message.contains("not https"), "{message}");
    assert!(message.ends_with("failed too."), "{message}");
}

/// What the feed at `base` offers, checked by the updater [`Updates::updater`] builds for a
/// build whose installers prefix is `installers`: the production setup, redirect policy
/// included.
async fn checked_as_built(
    u: &Updates,
    app: &tauri::App<MockRuntime>,
    base: &str,
    installers: Option<String>,
) -> Update {
    let feed = format!("{base}/feed.json").parse().unwrap();
    u.updater(app.handle(), feed, installers)
        .unwrap()
        .check()
        .await
        .unwrap()
        .expect("an update offered")
}

#[tokio::test]
async fn a_redirect_off_githubs_asset_hosts_is_not_followed() {
    let base = serve("9.9.9", Installer::Redirect).await;
    // Not from the installers prefix, or not to GitHub's asset hosts over https: the download
    // fails before any byte, and nothing is kept. Without the policy the redirect would be
    // followed to `/elsewhere.exe` and fail on the signature instead.
    for (installers, why) in [
        (None, "do not redirect"),
        (Some(format!("{base}/")), "not to GitHub"),
    ] {
        let app = app();
        let u = configured(&Dir::new("redirect-refused"));
        let update = checked_as_built(&u, &app, &base, installers).await;
        let message = error_of(&download(&u, &app, update).await);
        assert!(
            message.starts_with("Downloading Papote 9.9.9 failed: "),
            "{message}"
        );
        assert!(message.contains(why), "{message}");
        assert!(u.lock().installer.is_none());
    }
}
