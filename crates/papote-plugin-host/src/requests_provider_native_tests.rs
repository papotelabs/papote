//! `provider.detect` from a native backend, through the host's own requests of a native process
//! ([`Inner::native_requests`]): answered as for a runner, the grant read from the host.

use super::*;
use crate::callers::Callers;
use crate::sandbox::Sandbox;
use crate::{Catalog, Host};
use async_trait::async_trait;
use papote_core::fakes::RecordingSink;
use papote_core::plugin::PluginHost;
use papote_core::plugin::added::PluginGrant;
use papote_core::plugin::provider_detect::ProviderDetected;
use papote_core::plugin::provider_status::{
    ProviderPluginStatus, ProviderStatusSource, ProviderStatusUnavailable,
};
use papote_core::provider_pick::Picked;
use papote_core::time::Timestamp;
use serde_json::json;

/// Answers every check done.
struct Done;

#[async_trait]
impl ProviderStatusSource for Done {
    async fn status(
        &self,
        _provider: &str,
        _refresh: bool,
    ) -> Result<ProviderPluginStatus, ProviderStatusUnavailable> {
        Err(ProviderStatusUnavailable("not asked here".into()))
    }

    async fn detect(
        &self,
        provider: Picked,
    ) -> Result<ProviderDetected, ProviderStatusUnavailable> {
        Ok(ProviderDetected {
            provider: provider.id().to_owned(),
            pending: false,
        })
    }
}

fn slug() -> WorkspaceSlug {
    WorkspaceSlug::parse("dev").unwrap_or_else(|e| panic!("{e}"))
}

#[tokio::test]
async fn a_native_backend_granted_it_is_answered_and_one_not_granted_is_refused() {
    let dir = tempfile::tempdir().unwrap_or_else(|e| panic!("{e}"));
    for plugin in ["ollama", "mistral"] {
        let folder = dir.path().join("plugins").join(plugin);
        std::fs::create_dir_all(&folder).unwrap_or_else(|e| panic!("{e}"));
        let manifest = json!({
            "id": plugin, "name": plugin, "category": "Tools", "version": "1.0.0", "api": 1,
            "permissions": ["capability:provider.detect"]
        });
        std::fs::write(folder.join("plugin.json"), manifest.to_string())
            .unwrap_or_else(|e| panic!("{e}"));
    }
    let (catalog, warnings) = Catalog::load(&[dir.path().join("plugins")]);
    assert!(warnings.is_empty(), "{warnings:?}");
    let sandbox = Sandbox {
        runner: dir.path().join("no-runner"),
        app_data: dir.path().join("data"),
        home: None,
        proxy: None,
        secrets: Default::default(),
        claude: Default::default(),
        providers: ProviderSource(Arc::new(Done)),
        browser: Default::default(),
        terminal: Default::default(),
        run: Default::default(),
    };
    let sink = Arc::new(RecordingSink::default());
    let host = Host::with_sandbox(
        catalog,
        sink,
        "0.0.0-test",
        Default::default(),
        Some(sandbox),
    );
    let grant = |plugin: &str, granted: bool| {
        let found = host.found();
        let m = found.valid.iter().find(|m| m.id.as_str() == plugin);
        let m = m.unwrap_or_else(|| panic!("{plugin} is found"));
        let mut grant = PluginGrant::of(m, Timestamp(0));
        grant.permissions.host.clear();
        if granted {
            grant.permissions.host.push(HostCapability::ProviderDetect);
        }
        grant
    };
    host.set_added(
        &slug(),
        vec![grant("ollama", true), grant("mistral", false)],
    );
    let ask = |plugin: &str| {
        let slot = host
            .inner
            .slot(&slug(), plugin)
            .unwrap_or_else(|e| panic!("{e}"));
        let requests = host.inner.native_requests(&slot, &Callers::default());
        // A native backend may name the message it serves: ignored here.
        requests(PROVIDER_DETECT.into(), json!({ "serving": 3 }))
    };
    let answered = ask("ollama").await;
    assert_eq!(
        answered.map_err(|r| r.message),
        Ok(json!({ "provider": "ollama", "pending": false }))
    );
    let refused = ask("mistral").await.map_err(|r| r.message);
    assert!(
        matches!(&refused, Err(m) if m.contains("not granted")),
        "{refused:?}"
    );
}
