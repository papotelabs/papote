//! The plugin host as what the refusal desk knows of a plugin
//! ([`papote_core::plugin::refused_notice::PluginFacts`]): its manifest's name and what it asks
//! for as optional.
//!
//! The desk belongs to the host's event sink, so it is made before the host and bound to it
//! late, weakly: the host holds its sink, the sink the desk and the desk this. The desk must
//! not wait: both answers read a copy of the host's in-memory catalogue ([`Host::catalog`]),
//! never the store, and the host reports no activity while it holds the catalogue's write
//! lock, so the desk asking from the sink cannot wait on itself.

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
}

#[cfg(test)]
mod tests {
    // A broken test setup panics: that is a failing test.
    #![allow(clippy::unwrap_used, clippy::expect_used)]

    use super::*;
    use papote_core::fakes::RecordingSink;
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
        drop(host);
        assert_eq!(facts.name(&codex), None, "gone, and nothing kept it alive");
    }
}
