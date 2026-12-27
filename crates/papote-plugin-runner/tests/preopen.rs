//! The pre-opens hold across re-instantiation: the runner opens each granted folder once and
//! gives every instance those same handles, so a folder swapped for a link after the start is
//! not followed (wiki: Plugin sandbox › Which file roots are allowed). On Unix the swap is a
//! renamed folder and a symbolic link; on Windows a junction re-pointed after the start.

// Test helpers panic on a broken setup: that is a failing test, as an unwrap in a #[test] is.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use crate::common;

use common::{Lab, Runner, is_error, text};
use papote_core::plugin::sandbox::{Access, Preopen};
use serde_json::json;

/// A granted folder that does not exist yet (`${home}/.gemini` before `gemini` ever ran) does
/// not stop the start: the plugin finds no file there, may write nothing there, and the folder
/// is not created.
#[tokio::test]
async fn a_missing_granted_folder_starts_and_reads_fail_as_not_found() {
    let lab = Lab::new();
    let mut config = lab.config();
    for access in [Access::Read, Access::ReadWrite] {
        config.preopens.push(Preopen {
            host: lab.path(&format!("home/.missing-{access:?}")),
            guest: format!("/roots/.missing-{access:?}"),
            access,
        });
    }
    let mut r = Runner::start(&config).await;
    r.request("initialize", json!({})).await;
    for access in ["Read", "ReadWrite"] {
        let read = r
            .tool(
                "read",
                json!({ "path": format!("/roots/.missing-{access}/settings.json") }),
            )
            .await;
        assert!(text(&read).starts_with("NotFound"), "{access}: {read}");
        let write = r
            .tool(
                "write",
                json!({ "path": format!("/roots/.missing-{access}/new.txt"), "text": "x" }),
            )
            .await;
        assert!(is_error(&write), "{access}: {write}");
        assert!(!lab.path(&format!("home/.missing-{access}")).exists());
    }
    // The granted folders that exist are as before.
    let inside = r.tool("read", json!({ "path": "/workspace/a.txt" })).await;
    assert_eq!(text(&inside), "inside", "{inside}");
    r.stop().await;
    assert!(
        std::fs::read_dir(lab.path("app/empty-grant"))
            .unwrap()
            .next()
            .is_none()
    );
}

/// Makes `link` a junction to `target`, as the user may (`mklink /J` needs no privilege).
#[cfg(windows)]
async fn link_to(link: &std::path::Path, target: &std::path::Path) {
    let spec = papote_process::Spec::new("cmd")
        .args(["/c", "mklink", "/J"])
        .arg(link)
        .arg(target);
    let status = papote_process::spawn(&spec).unwrap().wait().await.unwrap();
    assert!(status.success(), "mklink /J failed");
}

/// Makes `link` a symbolic link to `target`, as a component may inside a read-write root (a
/// relative target such as `../../..`; wasi refuses only absolute ones).
#[cfg(unix)]
async fn link_to(link: &std::path::Path, target: &std::path::Path) {
    std::os::unix::fs::symlink(target, link).unwrap();
}

/// The handler limit of the two tests below. Only the call meant to outlast it runs under it:
/// they send no other handler call (no `initialize`), and their tool calls keep the default
/// tool limit, so a read that a loaded machine holds up is never ended in the place of the call
/// that must be (its answer would then prove nothing of what the new instance reaches).
const HANDLER_MS: u64 = 300;

/// The two ways a call ends an instance, by the `data.reason` of its failure, in the order the
/// tests below go through them: the second re-instantiation gets its handles from the first.
const ENDINGS: [&str; 2] = ["timeout", "unavailable"];

/// Has the runner instantiate the component again, and checks that it did. `timeout`: a handler
/// call that waits on the core (a `run.list` nobody answers) past [`HANDLER_MS`]. `unavailable`:
/// a trap of the component's own (`unreachable`).
async fn end_the_instance(r: &mut Runner, reason: &str) {
    // The instance to end has counted: one that outlived the call would count on from there.
    let counted = r.tool("count", json!({})).await;
    assert!(text(&counted).parse::<u64>().is_ok(), "{reason}: {counted}");
    let ended = if reason == "timeout" {
        r.request("runs", json!({ "method": "run.list", "params": {} }))
            .await
    } else {
        r.tool("trap", json!({})).await
    };
    assert_eq!(ended["error"]["code"], -32005, "{reason}: {ended}");
    assert_eq!(ended["error"]["data"]["reason"], reason, "{ended}");
    // A new instance: its count starts over.
    let again = r.tool("count", json!({})).await;
    assert_eq!(text(&again), "1", "after {reason}: {again}");
}

/// After a call ended its instance (a timeout, a trap), the runner instantiates the component
/// again. A pre-open replaced meanwhile by a link to a folder outside the grant must not be
/// reached by the new instance: on Unix the swap succeeds (a folder above the pre-open is
/// renamed and a link put in its place), and the new instance must still see the folder
/// granted at the start.
#[cfg(unix)]
#[tokio::test]
async fn a_preopen_swapped_for_a_link_is_not_followed_after_a_trap() {
    let lab = Lab::new();
    std::fs::create_dir_all(lab.path("elsewhere")).unwrap();
    std::fs::write(lab.path("elsewhere/secret.txt"), "secret").unwrap();
    // `/workspace/out` taken from `deep/out`, so that the swap can move `deep`, a folder no
    // pre-open holds.
    std::fs::create_dir_all(lab.path("deep/out")).unwrap();
    let mut config = lab.config();
    config.limits.handler_call_ms = HANDLER_MS;
    for p in &mut config.preopens {
        if p.guest == "/workspace/out" {
            p.host = lab.path("deep/out");
        }
    }
    let mut r = Runner::start(&config).await;
    let first = r
        .tool(
            "write",
            json!({ "path": "/workspace/out/b.txt", "text": "x" }),
        )
        .await;
    assert_eq!(text(&first), "written", "{first}");

    // Swap `deep` for a folder whose `out` is a link to `elsewhere`.
    std::fs::rename(lab.path("deep"), lab.path("deep-orig")).unwrap();
    std::fs::create_dir_all(lab.path("deep")).unwrap();
    link_to(&lab.path("deep/out"), &lab.path("elsewhere")).await;

    for reason in ENDINGS {
        end_the_instance(&mut r, reason).await;
        // Answered by the new instance, which finds no such file in the folder granted at the
        // start: an answer that only differed from the secret could be a call that failed.
        let read = r
            .tool("read", json!({ "path": "/workspace/out/secret.txt" }))
            .await;
        assert!(
            text(&read).starts_with("NotFound"),
            "after {reason}, the link was followed or the read was not answered: {read}"
        );
        // Still the folder granted at the start.
        let kept = r
            .tool("read", json!({ "path": "/workspace/out/b.txt" }))
            .await;
        assert_eq!(text(&kept), "x", "after {reason}: {kept}");
    }
    r.stop().await;
}

/// The Windows form of the swap: the granted folder is a junction to `a`, which the runner
/// resolves and opens at start. While it runs, `a` itself cannot be renamed (wasmtime holds it
/// without `FILE_SHARE_DELETE`), but the junction can be removed and made again to point at
/// `b`. After a call ended its instance (a timeout, a trap) the new one must still see `a`: the
/// handles opened at start, not the junction as it reads now.
#[cfg(windows)]
#[tokio::test]
async fn a_junction_repointed_after_the_start_is_not_followed_after_a_trap() {
    let lab = Lab::new();
    for (folder, file, content) in [("a", "a.txt", "granted"), ("b", "secret.txt", "secret")] {
        std::fs::create_dir_all(lab.path(folder)).unwrap();
        std::fs::write(lab.path(folder).join(file), content).unwrap();
    }
    let junction = lab.path("granted");
    link_to(&junction, &lab.path("a")).await;
    let mut config = lab.config();
    config.limits.handler_call_ms = HANDLER_MS;
    for p in &mut config.preopens {
        if p.guest == "/workspace/out" {
            p.host = junction.clone();
        }
    }
    let mut r = Runner::start(&config).await;
    let first = r
        .tool("read", json!({ "path": "/workspace/out/a.txt" }))
        .await;
    assert_eq!(text(&first), "granted", "{first}");

    // The folder opened cannot be moved away while the runner holds it.
    assert!(
        std::fs::rename(lab.path("a"), lab.path("a-moved")).is_err(),
        "the granted folder was renamed while the runner held it"
    );
    // The junction can: remove it (not its target) and point it at `b`.
    std::fs::remove_dir(&junction).unwrap();
    assert!(
        lab.path("a/a.txt").is_file(),
        "removing the junction kept its target"
    );
    link_to(&junction, &lab.path("b")).await;
    assert_eq!(
        std::fs::read_to_string(junction.join("secret.txt")).unwrap(),
        "secret",
        "the junction now leads to b"
    );

    for reason in ENDINGS {
        end_the_instance(&mut r, reason).await;
        // Answered by the new instance, which finds no such file in `a`: an answer that only
        // differed from the secret could be a call that failed.
        let read = r
            .tool("read", json!({ "path": "/workspace/out/secret.txt" }))
            .await;
        assert!(
            text(&read).starts_with("NotFound"),
            "after {reason}, the junction was followed or the read was not answered: {read}"
        );
        let kept = r
            .tool("read", json!({ "path": "/workspace/out/a.txt" }))
            .await;
        assert_eq!(text(&kept), "granted", "after {reason}: {kept}");
        // A write still lands in `a`, not in `b`.
        let new = format!("new-{reason}.txt");
        let wrote = r
            .tool(
                "write",
                json!({ "path": format!("/workspace/out/{new}"), "text": "x" }),
            )
            .await;
        assert_eq!(text(&wrote), "written", "after {reason}: {wrote}");
        assert!(lab.path("a").join(&new).is_file(), "after {reason}");
        assert!(!lab.path("b").join(&new).exists(), "after {reason}");
    }
    r.stop().await;
}
