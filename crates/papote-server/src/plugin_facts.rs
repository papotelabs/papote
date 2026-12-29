//! The plugin host as what the refusal desk knows of a plugin
//! ([`papote_core::plugin::refused_notice::PluginFacts`]): its manifest's name, what it asks
//! for (as optional or not), and what its Blocked list covers in a workspace.
//!
//! The desk belongs to the host's event sink, so it is made before the host and bound to it
//! late, weakly: the host holds its sink, the sink the desk and the desk this. The desk must
//! not wait: the manifest answers read a copy of the host's in-memory catalogue
//! ([`Host::catalog`]), never the store, and the host reports no activity while it holds the
//! catalogue's write lock; the Blocked answer tries the host's added plugins without waiting
//! ([`Host::grant_now`]), so the desk asking from the sink cannot wait on itself.

use papote_core::ids::WorkspaceSlug;
use papote_core::permission_items::Item;
use papote_core::plugin::manifest::Manifest;
use papote_core::plugin::names::PluginId;
use papote_core::plugin::refused_notice::{self, PluginFacts};
use papote_plugin_host::Host;
use std::sync::{Arc, OnceLock, Weak};

/// The host, once bound. Unbound or gone, nothing is known of any plugin.
#[derive(Default)]
pub(crate) struct LatePluginFacts(OnceLock<Weak<Host>>);

impl LatePluginFacts {
    /// Binds `host`; a second bind is ignored.
    pub(crate) fn bind(&self, host: &Arc<Host>) {
        let _ = self.0.set(Arc::downgrade(host));
    }

    /// What `read` finds in the manifest of `plugin` as the host holds it now, when it has one.
    fn manifest<T>(&self, plugin: &PluginId, read: impl FnOnce(&Manifest) -> T) -> Option<T> {
        let catalog = self.0.get()?.upgrade()?.catalog();
        Some(read(catalog.get(plugin.as_str())?.manifest.as_ref().ok()?))
    }
}

impl PluginFacts for LatePluginFacts {
    fn name(&self, plugin: &PluginId) -> Option<String> {
        self.manifest(plugin, |m| m.name.clone())
    }

    fn is_optional(&self, plugin: &PluginId, item: &Item) -> bool {
        let optional = |m: &Manifest| refused_notice::is_optional(&m.requests, item);
        self.manifest(plugin, optional).unwrap_or(false)
    }

    fn asks_for(&self, plugin: &PluginId, item: &Item) -> bool {
        let asks = |m: &Manifest| refused_notice::asks_for(&m.requests, item);
        self.manifest(plugin, asks).unwrap_or(false)
    }

    /// Read from the host's added plugins without waiting ([`Host::grant_now`]): `false` while
    /// another holds them.
    fn is_blocked(&self, workspace: &WorkspaceSlug, plugin: &PluginId, item: &Item) -> bool {
        let host = self.0.get().and_then(Weak::upgrade);
        let grant = host.and_then(|h| h.grant_now(workspace, plugin.as_str()));
        grant.is_some_and(|g| refused_notice::is_blocked(&g, item))
    }
}

#[cfg(test)]
mod tests {
    // A broken test setup panics: that is a failing test.
    #![allow(clippy::unwrap_used, clippy::expect_used)]

    use super::*;
    use papote_core::fakes::RecordingSink;
    use papote_core::plugin::PluginHost;
    use papote_core::plugin::added::PluginGrant;
    use papote_core::time::Timestamp;
    use papote_plugin_host::Catalog;

    #[tokio::test]
    async fn the_hosts_manifests_name_a_plugin_and_say_what_is_optional() {
        let dir = tempfile::tempdir().unwrap();
        let folder = dir.path().join("codex");
        std::fs::create_dir_all(&folder).unwrap();
        let manifest = serde_json::json!({
            "id": "codex", "name": "Codex", "version": "1.0.0", "api": 1,
            "permissions": [{ "item": "program:codex", "optional": true }, "program:git"],
        });
        std::fs::write(folder.join("plugin.json"), manifest.to_string()).unwrap();
        let (catalog, warnings) = Catalog::load(&[dir.path().to_path_buf()]);
        assert!(warnings.is_empty(), "{warnings:?}");
        let sink = Arc::new(RecordingSink::default());
        let host = Arc::new(Host::new(catalog, sink, "0.0.0-test"));
        let codex = PluginId::parse("codex").unwrap();
        let item = |text: &str| Item::parse(text).unwrap();

        let facts = LatePluginFacts::default();
        assert_eq!(facts.name(&codex), None, "not bound yet");
        facts.bind(&host);
        assert_eq!(facts.name(&codex).as_deref(), Some("Codex"));
        assert!(facts.is_optional(&codex, &item("program:codex")));
        assert!(!facts.is_optional(&codex, &item("program:git")), "required");
        let notes = PluginId::parse("notes").unwrap();
        assert_eq!(facts.name(&notes), None, "a plugin the host did not find");
        assert!(!facts.is_optional(&notes, &item("program:codex")));
        assert!(facts.asks_for(&codex, &item("program:codex")), "optional");
        assert!(facts.asks_for(&codex, &item("program:git")), "required");
        assert!(!facts.asks_for(&codex, &item("program:rg")));
        assert!(!facts.asks_for(&notes, &item("program:codex")));

        // Blocked in one workspace, as the host holds its added plugins; not in another.
        let ws = WorkspaceSlug::parse("main").unwrap();
        let other = WorkspaceSlug::parse("other").unwrap();
        assert!(
            !facts.is_blocked(&ws, &codex, &item("program:rg")),
            "not added"
        );
        let found = host.catalog();
        let manifest = found.get("codex").unwrap().manifest.as_ref().unwrap();
        let mut grant = PluginGrant::of(manifest, Timestamp(0));
        grant.block_item(item("program:rg"));
        host.set_added(&ws, vec![grant]);
        assert!(facts.is_blocked(&ws, &codex, &item("program:rg")));
        assert!(
            !facts.is_blocked(&ws, &codex, &item("program:git")),
            "granted"
        );
        assert!(!facts.is_blocked(&other, &codex, &item("program:rg")));
        drop(host);
        assert_eq!(facts.name(&codex), None, "gone, and nothing kept it alive");
        assert!(!facts.is_blocked(&ws, &codex, &item("program:rg")));
    }
}
