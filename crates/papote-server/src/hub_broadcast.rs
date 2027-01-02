//! What the hub sends to every connection past `hello`, outside any topic: plugins reloaded,
//! installed or updated, and Papote-wide settings changed ([`Hub::tell_all`]).

use super::Hub;
use crate::provider_admin::ProviderAdmin;
use crate::rpc::notification;
use papote_core::experimental::{EXPERIMENTAL_CHANGED, ExperimentalFlags};
use papote_core::plugin::auto_update::{PLUGIN_AUTO_UPDATED, PluginAutoUpdated};
use papote_core::plugin::install_package::{PLUGIN_INSTALLED_CHANGED, PluginInstalledChanged};
use papote_core::plugin::reload::{PLUGIN_RELOADED, PluginReloaded};
use papote_core::plugin::sources_view::{PLUGIN_SOURCES_CHANGED, PluginSourcesChanged};
use papote_core::plugin::updates::{PLUGIN_UPDATES_CHANGED, PluginUpdatesChanged};
use papote_core::provider_list::{PROVIDERS_CHANGED, ProvidersView};
use std::sync::Arc;

impl Hub {
    /// Sends `plugin.reloaded` to every connection: a plugin's manifest, views and processes
    /// were read and started again (**Reload**); every window reloads its open views.
    pub fn plugin_reloaded(&self, reloaded: &PluginReloaded) {
        self.tell_all(notification(PLUGIN_RELOADED, reloaded));
    }

    /// Sends `plugin.installedChanged` to every connection: an installed plugin was installed,
    /// undone or removed; every window reads `plugin.installed` again.
    pub fn plugin_installed_changed(&self, changed: &PluginInstalledChanged) {
        self.tell_all(notification(PLUGIN_INSTALLED_CHANGED, changed));
    }

    /// Sends `plugin.sourcesChanged` to every connection: a saved source or the plugin update
    /// settings changed; every window reads `plugin.sources` again.
    pub fn plugin_sources_changed(&self) {
        self.tell_all(notification(
            PLUGIN_SOURCES_CHANGED,
            &PluginSourcesChanged {},
        ));
    }

    /// Sends `plugin.updatesChanged` to every connection: the update offers changed; every
    /// window reads `plugin.updates` again.
    pub fn plugin_updates_changed(&self, changed: &PluginUpdatesChanged) {
        self.tell_all(notification(PLUGIN_UPDATES_CHANGED, changed));
    }

    /// Sends `experimental.changed` to every connection: an experimental flag changed; its
    /// params are every flag after the change.
    pub fn experimental_changed(&self, flags: &ExperimentalFlags) {
        self.tell_all(notification(EXPERIMENTAL_CHANGED, flags));
    }

    /// Sends `general.changed` to every connection: a Papote-wide setting changed; its params
    /// are the whole view after the change.
    pub fn general_changed(&self, view: &papote_core::general::GeneralSettingsView) {
        self.tell_all(notification(papote_core::general::GENERAL_CHANGED, view));
    }

    /// Sends `plugin.autoUpdated` to every connection: the auto-update policy applied an update
    /// by itself (a bell entry says the same, with Undo).
    pub fn plugin_auto_updated(&self, updated: &PluginAutoUpdated) {
        self.tell_all(notification(PLUGIN_AUTO_UPDATED, updated));
    }

    /// Sends `providers.changed` to every connection: the provider list changed (a Detect, a
    /// provider checked again for a plugin, a default chosen, by anyone); its params are the
    /// whole view after the change. Each window lists its model choices again.
    pub fn providers_changed(&self, view: &ProvidersView) {
        self.tell_all(notification(PROVIDERS_CHANGED, view));
    }

    /// Has `providers` tell every window of each change of its list, from now on.
    pub fn tell_provider_changes(self: &Arc<Self>, providers: &ProviderAdmin) {
        let hub = self.clone();
        providers.on_change(Arc::new(move |view| hub.providers_changed(view)));
    }
}
