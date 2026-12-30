//! A wasm plugin folder and a host over it, shared by the tests that drive wasm plugins through
//! `papote-plugin-host` (`host.rs`, `host_compile.rs`).

// Test helpers panic on a broken setup: that is a failing test, as an unwrap in a #[test] is.
#![allow(clippy::unwrap_used, clippy::expect_used, dead_code)]

use papote_core::fakes::RecordingSink;
use papote_core::ids::WorkspaceSlug;
use papote_core::plugin::PluginHost;
use papote_core::plugin::added::PluginGrant;
use papote_core::plugin::install::{InstallOrigin, PluginOrigin};
use papote_core::plugin::manifest::BackendKind;
use papote_core::plugin::names::PluginId;
use papote_core::time::Timestamp;
use papote_plugin_host::{Catalog, Host, Sandbox, Timeouts};
use serde_json::json;
use sha2::{Digest, Sha256};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

/// The runner of this package, built by cargo for these tests.
pub fn built_runner() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_papote-plugin-runner"))
}

pub fn ws() -> WorkspaceSlug {
    WorkspaceSlug::parse("dev").unwrap()
}

pub fn id() -> PluginId {
    PluginId::parse("sandboxed").unwrap()
}

/// Timeouts long enough for a debug build of wasmtime compiling the component.
pub fn slow_timeouts() -> Timeouts {
    Timeouts {
        start: Duration::from_secs(120),
        ..Timeouts::default()
    }
}

/// A plugin folder holding the test component, a wasm manifest, and the app's data folder.
pub struct Lab {
    pub dir: tempfile::TempDir,
}

impl Lab {
    pub fn new() -> Self {
        Self::with_permissions(json!({}))
    }

    /// The lab, the manifest asking for `permissions` (granted as asked).
    pub fn with_permissions(permissions: serde_json::Value) -> Self {
        Self::with_contributions(permissions, json!({}))
    }

    /// [`Lab::with_permissions`], the manifest also contributing `contribute`; each view it
    /// names gets an empty module, so the catalog finds it.
    pub fn with_contributions(
        permissions: serde_json::Value,
        contribute: serde_json::Value,
    ) -> Self {
        let dir = tempfile::tempdir().unwrap();
        let plugin = dir.path().join("plugins/sandboxed");
        std::fs::create_dir_all(&plugin).unwrap();
        let component =
            PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/test-plugin.wasm");
        std::fs::copy(component, plugin.join("backend.wasm")).unwrap();
        let views = contribute
            .as_object()
            .into_iter()
            .flat_map(|slots| slots.values().filter_map(|list| list.as_array()).flatten());
        for view in views.filter_map(|entry| entry["view"].as_str()) {
            let path = plugin.join(view);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, "export {};").unwrap();
        }
        let manifest = json!({
            "id": "sandboxed", "name": "Sandboxed", "version": "1.0.0", "api": 1,
            "backend": { "kind": "wasm", "component": "backend.wasm" },
            "permissions": permissions,
            "settings": { "level": { "type": "integer", "default": 3 } },
            "contribute": contribute,
        });
        std::fs::write(plugin.join("plugin.json"), manifest.to_string()).unwrap();
        Self { dir }
    }

    pub fn app_data(&self) -> PathBuf {
        self.dir.path().join("app")
    }

    /// The component in the plugin's folder.
    pub fn component(&self) -> PathBuf {
        self.dir.path().join("plugins/sandboxed/backend.wasm")
    }

    /// The compiled-code files of the plugin.
    pub fn compiled(&self) -> Vec<PathBuf> {
        let Ok(list) = std::fs::read_dir(self.app_data().join("compiled/sandboxed")) else {
            return Vec::new();
        };
        list.flatten()
            .map(|e| e.path())
            .filter(|p| p.extension().is_some_and(|x| x == "cwasm"))
            .collect()
    }

    pub fn host(&self, runner: PathBuf) -> Host {
        self.host_with_home(runner, None)
    }

    /// The host, `${home}` being `home`.
    pub fn host_with_home(&self, runner: PathBuf, home: Option<PathBuf>) -> Host {
        self.host_with(runner, home, slow_timeouts(), |_| {})
    }

    /// The host with `timeouts`, the plugin added to `dev` with its grant as `edit` leaves it.
    pub fn host_with(
        &self,
        runner: PathBuf,
        home: Option<PathBuf>,
        timeouts: Timeouts,
        edit: impl Fn(&mut PluginGrant),
    ) -> Host {
        self.host_in(self.sandbox(runner, home), timeouts, edit).0
    }

    /// The sandbox over `runner`, `${home}` being `home`.
    fn sandbox(&self, runner: PathBuf, home: Option<PathBuf>) -> Sandbox {
        Sandbox {
            runner,
            app_data: self.app_data(),
            home,
            proxy: None,
            secrets: Default::default(),
            claude: Default::default(),
            providers: Default::default(),
            browser: Default::default(),
            terminal: Default::default(),
            run: Default::default(),
        }
    }

    /// The host over `sandbox`, the plugin added as in [`Lab::host_with`]; with its sink.
    pub fn host_in(
        &self,
        sandbox: Sandbox,
        timeouts: Timeouts,
        edit: impl Fn(&mut PluginGrant),
    ) -> (Host, Arc<RecordingSink>) {
        self.host_over(self.catalog(false), sandbox, timeouts, edit)
    }

    /// [`Lab::host_with`] without `${home}`, the plugin read as an installed one (a local
    /// folder's is what the catalogue reads by default).
    pub fn host_installed(&self, runner: PathBuf, edit: impl Fn(&mut PluginGrant)) -> Host {
        let sandbox = self.sandbox(runner, None);
        self.host_over(self.catalog(true), sandbox, slow_timeouts(), edit)
            .0
    }

    /// The lab's plugins, each read as installed when `installed`.
    fn catalog(&self, installed: bool) -> Catalog {
        let (mut catalog, warnings) = Catalog::load(&[self.dir.path().join("plugins")]);
        assert!(warnings.is_empty(), "{warnings:?}");
        if installed {
            catalog.entries = (catalog.entries.iter())
                .map(|e| {
                    let mut e = (**e).clone();
                    e.origin = PluginOrigin::Installed {
                        origin: InstallOrigin::Recovered,
                        installed_at: Timestamp(0),
                        previous: None,
                    };
                    Arc::new(e)
                })
                .collect();
        }
        catalog
    }

    /// The host over `catalog` and `sandbox`, the plugin added as in [`Lab::host_with`].
    fn host_over(
        &self,
        catalog: Catalog,
        sandbox: Sandbox,
        timeouts: Timeouts,
        edit: impl Fn(&mut PluginGrant),
    ) -> (Host, Arc<RecordingSink>) {
        let sink = Arc::new(RecordingSink::default());
        let recording = sink.clone();
        let host = Host::with_sandbox(catalog, sink, "0.0.0-test", timeouts, Some(sandbox));
        let grants = host
            .found()
            .valid
            .iter()
            .map(|m| {
                let mut g = PluginGrant::of(m, Timestamp(0));
                // As the gateway records it when a wasm plugin is added.
                g.component_sha256 =
                    (g.backend == BackendKind::Wasm).then(|| sha256_hex(&self.component()));
                edit(&mut g);
                g
            })
            .collect();
        host.set_added(&ws(), grants);
        (host, recording)
    }
}

/// The SHA-256 of the file at `path`, lowercase hex.
pub fn sha256_hex(path: &std::path::Path) -> String {
    let bytes = std::fs::read(path).unwrap();
    Sha256::digest(&bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}
