//! `noFolder` in `unusableHere`: a wasm plugin whose `files.*` names `${workspace}` is flagged
//! in a workspace without a folder, added or not, and its view is published again on
//! `workspace/<slug>/plugins` when the workspace gains or loses its folder. Native plugins and
//! plugins that do not name `${workspace}` are neither flagged nor published. Nothing is
//! started: no runner needed.

// Test helpers panic on a broken setup: that is a failing test, as an unwrap in a #[test] is.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use papote_core::fakes::RecordingSink;
use papote_core::ids::WorkspaceSlug;
use papote_core::plugin::PluginHost;
use papote_core::plugin::added::PluginGrant;
use papote_core::time::Timestamp;
use papote_core::view::{PatchOp, Topic};
use papote_plugin_host::{Catalog, Host, Sandbox, Timeouts};
use serde_json::{Value, json};
use std::path::Path;
use std::sync::Arc;

fn ws() -> WorkspaceSlug {
    WorkspaceSlug::parse("dev").unwrap()
}

/// `repo` (wasm, `${workspace}/.git`, not added), `added` (wasm, `${workspace}`, added),
/// `native` (native, `${workspace}`, added) and `cargo` (wasm, `${home}/.cargo`, added).
fn host(dir: &Path) -> (Host, Arc<RecordingSink>) {
    let plugins = dir.join("plugins");
    let write = |id: &str, kind: &str, root: &str| {
        let folder = plugins.join(id);
        std::fs::create_dir_all(folder.join("bin")).unwrap();
        std::fs::write(folder.join("backend.wasm"), b"\0asm").unwrap();
        std::fs::write(folder.join("bin").join("tool"), b"").unwrap();
        let backend = if kind == "wasm" {
            json!({ "kind": "wasm", "component": "backend.wasm" })
        } else {
            json!({ "kind": "native", "run": ["./bin/tool"] })
        };
        let m = json!({ "id": id, "name": id, "version": "1.0.0", "api": 1, "backend": backend,
            "power": kind != "wasm", "permissions": { "files": { "read": [root] } } });
        std::fs::write(folder.join("plugin.json"), m.to_string()).unwrap();
    };
    write("repo", "wasm", "${workspace}/.git");
    write("added", "wasm", "${workspace}");
    write("native", "native", "${workspace}");
    write("cargo", "wasm", "${home}/.cargo");
    let (catalog, warnings) = Catalog::load(&[plugins]);
    assert!(warnings.is_empty(), "{warnings:?}");
    let sandbox = Sandbox {
        runner: dir.join("no-runner"),
        app_data: dir.join("app"),
        home: Some(dir.join("home")),
        proxy: None,
        secrets: Default::default(),
        claude: Default::default(),
        providers: Default::default(),
        browser: Default::default(),
        terminal: Default::default(),
        run: Default::default(),
    };
    let sink = Arc::new(RecordingSink::default());
    let host = Host::with_sandbox(
        catalog,
        sink.clone(),
        "0.0.0-test",
        Timeouts::default(),
        Some(sandbox),
    );
    let grants = host
        .found()
        .valid
        .iter()
        .filter(|m| m.id.as_str() != "repo")
        .map(|m| {
            let mut g = PluginGrant::of(m, Timestamp(0));
            g.component_sha256 = Some("0".repeat(64));
            g
        })
        .collect();
    host.set_added(&ws(), grants);
    (host, sink)
}

/// The `unusableHere` reasons of each plugin in the snapshot, by id.
fn reasons(host: &Host) -> Vec<(String, Vec<Value>)> {
    host.snapshot(&ws())
        .views()
        .map(|v| {
            let reasons = v
                .unusable_here
                .iter()
                .map(|u| json!([u.root, u.reason]))
                .collect();
            (v.id.clone(), reasons)
        })
        .collect()
}

/// The plugin keys whose whole view was published on the topic since `from`, each with its
/// `unusableHere` (a patch inside a view, such as its `settings`, is left out).
fn published(sink: &RecordingSink, from: usize) -> Vec<(String, Value)> {
    sink.ops()
        .into_iter()
        .skip(from)
        .filter(|(t, _)| *t == Topic::Plugins(ws()))
        .filter_map(|(_, op)| match op {
            PatchOp::Set { path, value } => {
                let path = serde_json::to_value(path).unwrap();
                if path.as_array()?.len() != 2 {
                    return None;
                }
                Some((path[1].as_str()?.to_owned(), value["unusableHere"].clone()))
            }
            PatchOp::Append { .. } => None,
        })
        .collect()
}

#[tokio::test]
async fn workspace_roots_are_flagged_until_the_workspace_has_a_folder() {
    let dir = tempfile::tempdir().unwrap();
    let (host, sink) = host(dir.path());
    let flagged = |root: &str| vec![json!([root, "noFolder"])];
    let mut want = vec![
        ("added".to_owned(), flagged("${workspace}")),
        ("cargo".to_owned(), vec![]),
        ("native".to_owned(), vec![]),
        ("repo".to_owned(), flagged("${workspace}/.git")),
    ];
    assert_eq!(reasons(&host), want);
    // The store page has no workspace: never `noFolder`.
    assert!(host.details("repo").await.unwrap().unusable_here.is_empty());

    let from = sink.ops().len();
    host.set_workspace_folder(&ws(), Some(dir.path().join("work")));
    assert_eq!(
        published(&sink, from),
        [
            ("added".to_owned(), json!([])),
            ("repo".to_owned(), json!([])),
        ],
        "only the wasm plugins naming ${{workspace}}, added or not"
    );
    for (_, r) in &mut want {
        r.clear();
    }
    assert_eq!(reasons(&host), want);

    // Another folder changes no reason: nothing is published for it.
    let from = sink.ops().len();
    host.set_workspace_folder(&ws(), Some(dir.path().join("elsewhere")));
    assert!(published(&sink, from).is_empty());

    // The folder cleared: flagged again.
    let from = sink.ops().len();
    host.set_workspace_folder(&ws(), None);
    assert_eq!(
        published(&sink, from),
        [
            ("added".to_owned(), json!([["${workspace}", "noFolder"]])),
            (
                "repo".to_owned(),
                json!([["${workspace}/.git", "noFolder"]])
            ),
        ]
        .map(|(k, v)| {
            let v = v
                .as_array()
                .unwrap()
                .iter()
                .map(|p| json!({ "root": p[0], "reason": p[1] }))
                .collect::<Vec<_>>();
            (k, json!(v))
        })
    );
}
