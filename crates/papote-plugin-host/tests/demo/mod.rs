//! The repository's plugins (`plugins/`) with the demo run as it ships: its wasm component
//! (`plugins/demo/dist/backend/demo.wasm`, built by `pnpm build:plugins` at the repository root)
//! started by the real `papote-plugin-runner`, which cargo builds beside these tests'
//! executables (`target/<profile>/`) when the whole workspace is tested. A missing runner or
//! component fails the test, saying how to build it.
//!
//! Each [`Demo`] has its own app data folder (the roll count persists in the demo's `${data}`)
//! and its own workspace folder (the demo's grant names `${workspace}`).

// Test helpers panic on a broken setup: that is a failing test, as an unwrap in a #[test] is.
// Each test file uses its own part of these helpers (dead_code).
#![allow(clippy::unwrap_used, clippy::expect_used, dead_code)]

use papote_core::fakes::RecordingSink;
use papote_core::plugin::PluginHost;
use papote_core::plugin::added::PluginGrant;
use papote_core::plugin::manifest::BackendKind;
use papote_core::time::Timestamp;
use papote_plugin_host::{Catalog, Host, Sandbox, Timeouts, runner_beside};
use sha2::{Digest, Sha256};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

/// The repository's `plugins/` folder.
pub fn plugins_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../plugins")
}

/// The demo's built component.
pub fn component() -> PathBuf {
    let path = plugins_dir().join("demo/dist/backend/demo.wasm");
    assert!(
        path.is_file(),
        "{} is missing: build the demo first (`pnpm install` then `pnpm build:plugins` at the \
         repository root; needs `rustup target add wasm32-wasip2`)",
        path.display()
    );
    path
}

/// The runner cargo built beside this test's executable (`target/<profile>/deps/..`).
pub fn runner() -> PathBuf {
    let exe = std::env::current_exe().unwrap();
    let runner = runner_beside(exe.parent().unwrap()).unwrap();
    assert!(
        runner.is_file(),
        "{} is missing: run `cargo build -p papote-plugin-runner` (or test the whole \
         workspace, which builds it)",
        runner.display()
    );
    runner
}

/// Long enough for a debug build of the runner compiling the component on its first start.
pub fn timeouts() -> Timeouts {
    Timeouts {
        start: Duration::from_secs(120),
        ..Timeouts::default()
    }
}

/// A fresh app data folder and workspace folder for the demo.
pub struct Demo {
    pub dir: tempfile::TempDir,
}

impl Demo {
    /// The folders, the workspace folder holding two files for the demo to list.
    pub fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        let work = dir.path().join("work");
        std::fs::create_dir_all(&work).unwrap();
        std::fs::write(work.join("a.txt"), b"a").unwrap();
        std::fs::write(work.join("b.txt"), b"b").unwrap();
        Self { dir }
    }

    /// The workspace's folder, `${workspace}`.
    pub fn work(&self) -> PathBuf {
        self.dir.path().join("work")
    }

    /// The sandbox the host starts wasm plugins with.
    pub fn sandbox(&self) -> Sandbox {
        Sandbox {
            runner: runner(),
            app_data: self.dir.path().join("app"),
            home: None,
            proxy: None,
            secrets: Default::default(),
            claude: Default::default(),
            providers: Default::default(),
            browser: Default::default(),
            terminal: Default::default(),
            run: Default::default(),
        }
    }

    /// A host over the repository's plugins with this sandbox; nothing added.
    pub fn host(&self) -> (Host, Arc<RecordingSink>) {
        let (catalog, warnings) = Catalog::load(&[plugins_dir()]);
        assert!(warnings.is_empty(), "{warnings:?}");
        let sink = Arc::new(RecordingSink::default());
        let host = Host::with_sandbox(
            catalog,
            sink.clone(),
            "0.0.0-test",
            timeouts(),
            Some(self.sandbox()),
        );
        (host, sink)
    }
}

/// The grants of the plugins `ids` (all found when empty), added `at`, as the gateway records
/// them: the demo's with its component's hash.
pub fn grants(host: &Host, ids: &[&str], at: i64) -> Vec<PluginGrant> {
    host.found()
        .valid
        .iter()
        .filter(|m| ids.is_empty() || ids.contains(&m.id.as_str()))
        .map(|m| {
            let mut g = PluginGrant::of(m, Timestamp(at));
            if m.id.as_str() == "demo" {
                assert_eq!(g.backend, BackendKind::Wasm);
                g.component_sha256 = Some(sha256_hex(&component()));
            }
            g
        })
        .collect()
}

/// The SHA-256 of the file at `path`, lowercase hex.
pub fn sha256_hex(path: &std::path::Path) -> String {
    Sha256::digest(std::fs::read(path).unwrap())
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}
