//! The wrapped `wasi:filesystem` (wiki: Plugin sandbox › `wasi:filesystem`): each open and
//! each refusal of the component is reported as `activity`, with the host path the component's
//! fixed name stands for, read or write; and the wrapper changes nothing of what the pre-opens
//! allow and refuse.

// Test helpers panic on a broken setup: that is a failing test, as an unwrap in a #[test] is.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use crate::common;

use common::{Lab, Runner, is_error, text};
use serde_json::{Value, json};
use std::path::{Path, PathBuf};

/// The params of the file activities seen so far, forgetting them.
fn file_uses(r: &mut Runner) -> Vec<Value> {
    let seen = std::mem::take(&mut r.notifications);
    seen.into_iter()
        .filter(|n| n["method"] == "activity" && n["params"]["interface"] == "filesystem")
        .map(|n| n["params"].clone())
        .collect()
}

/// The one use of `target` among `uses`.
fn use_of<'a>(uses: &'a [Value], target: &Path) -> &'a Value {
    let found: Vec<&Value> = uses
        .iter()
        .filter(|u| u["target"].as_str().is_some_and(|t| Path::new(t) == target))
        .collect();
    assert_eq!(found.len(), 1, "{} in {uses:#?}", target.display());
    found[0]
}

fn under(lab: &Lab, parts: &[&str]) -> PathBuf {
    parts.iter().fold(lab.path(""), |p, part| p.join(part))
}

#[tokio::test]
async fn an_open_is_reported_with_its_host_path_and_access() {
    let lab = Lab::new();
    let mut r = Runner::start(&lab.config()).await;
    r.request("initialize", json!({})).await;
    file_uses(&mut r);

    let read = r.tool("read", json!({ "path": "/workspace/a.txt" })).await;
    assert_eq!(text(&read), "inside", "{read}");
    let uses = file_uses(&mut r);
    let a = use_of(&uses, &under(&lab, &["ws", "a.txt"]));
    assert_eq!(a["outcome"], "allowed", "{a}");
    assert_eq!(a["access"], "read", "{a}");
    assert_eq!(a["count"], 1, "{a}");
    // The component's name never shows: the host path does.
    assert!(!a["target"].as_str().unwrap().contains("/workspace"), "{a}");

    let out = r
        .tool(
            "write",
            json!({ "path": "/workspace/out/b.txt", "text": "made" }),
        )
        .await;
    assert_eq!(text(&out), "written", "{out}");
    let uses = file_uses(&mut r);
    let b = use_of(&uses, &under(&lab, &["ws", "out", "b.txt"]));
    assert_eq!(
        (&b["outcome"], &b["access"]),
        (&json!("allowed"), &json!("write"))
    );
    r.stop().await;
}

#[tokio::test]
async fn refusals_are_reported_and_still_refused() {
    let lab = Lab::new();
    let mut r = Runner::start(&lab.config()).await;
    r.request("initialize", json!({})).await;
    file_uses(&mut r);

    // A write in a read-only root.
    let write = r
        .tool(
            "write",
            json!({ "path": "/workspace/new.txt", "text": "x" }),
        )
        .await;
    assert!(text(&write).starts_with("PermissionDenied"), "{write}");
    assert!(!lab.path("ws/new.txt").exists());
    let uses = file_uses(&mut r);
    let refused = use_of(&uses, &under(&lab, &["ws", "new.txt"]));
    assert_eq!(refused["outcome"], "refused", "{refused}");
    assert_eq!(refused["access"], "write", "{refused}");
    assert_eq!(
        refused["reason"], "/workspace is granted read-only",
        "{refused}"
    );

    // `..` out of a root: refused by cap-std as before, reported where it pointed. (Two
    // targets: a second refusal of the same file in the window would be folded.)
    std::fs::write(lab.path("other.txt"), "secret").unwrap();
    for (escape, target) in [
        ("/workspace/../outside.txt", "outside.txt"),
        ("/workspace/out/../../other.txt", "other.txt"),
    ] {
        let got = r.tool("read", json!({ "path": escape })).await;
        assert!(
            text(&got).starts_with("PermissionDenied"),
            "{escape}: {got}"
        );
        assert_ne!(text(&got), "secret", "{escape} was read");
        let uses = file_uses(&mut r);
        let out = use_of(&uses, &lab.path(target));
        assert_eq!(out["outcome"], "refused", "{escape}: {out}");
        assert_eq!(out["access"], "read", "{escape}: {out}");
        assert_eq!(
            out["reason"], "outside the folders granted to the plugin",
            "{escape}: {out}"
        );
    }

    // Names no pre-open has never reach the host: still refused, by the component's libc.
    let host_path = lab.path("outside.txt").display().to_string();
    for escape in [host_path.as_str(), "/home/x", "/compiled"] {
        let got = r.tool("read", json!({ "path": escape })).await;
        assert!(is_error(&got), "{escape} was reached: {got}");
        assert!(text(&got).contains("pre-opened"), "{escape}: {got}");
    }
    r.stop().await;
}

#[tokio::test]
async fn many_opens_are_folded_into_one_report_per_folder() {
    let lab = Lab::new();
    for i in 0..30 {
        std::fs::write(lab.path(&format!("ws/f{i}.txt")), "x").unwrap();
    }
    let mut r = Runner::start(&lab.config()).await;
    r.request("initialize", json!({})).await;
    file_uses(&mut r);
    for i in 0..30 {
        let got = r
            .tool("read", json!({ "path": format!("/workspace/f{i}.txt") }))
            .await;
        assert_eq!(text(&got), "x", "{got}");
    }
    // The window may have closed meanwhile (every 2 s); ending the runner closes the last one.
    let mut reports = file_uses(&mut r);
    let (ended, rest) = r.stop_with_notifications().await;
    assert!(ended);
    reports.extend(
        rest.into_iter()
            .filter(|n| n["method"] == "activity" && n["params"]["interface"] == "filesystem")
            .map(|n| n["params"].clone()),
    );
    let total: u64 = reports.iter().map(|p| p["count"].as_u64().unwrap()).sum();
    assert!(total >= 30, "{total} uses for 30 reads: {reports:#?}");
    assert!(reports.len() < 30, "not folded: {reports:#?}");
    let folded: Vec<&Value> = reports.iter().filter(|p| p["count"] != 1).collect();
    assert!(!folded.is_empty(), "{reports:#?}");
    for p in folded {
        assert_eq!(
            Path::new(p["target"].as_str().unwrap()),
            lab.path("ws"),
            "{p}"
        );
        assert_eq!(
            (&p["access"], &p["outcome"]),
            (&json!("read"), &json!("allowed"))
        );
    }
}
