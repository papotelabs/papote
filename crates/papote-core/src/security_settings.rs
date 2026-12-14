//! The security settings as `papote.get_security_settings` and `papote.set_security_settings`
//! read them ([`crate::security_settings_tool`]): the approval levels and what the workspace
//! changes in them, the Risk sizes table, Papote's own permissions in the workspace and the
//! names of the secrets. Never a secret's value: nothing here can hold one.
//!
//! The engine keeps the levels, the sizes and Papote's grant itself. The secret store is the
//! server's ([`crate::secret_store::service::SecretService`]), reached through
//! [`SecretNames`]: its names and state, and the removal of one value over the code of
//! `secrets.clear`, so every window follows on the topic `secrets` and the plugin's running
//! processes hear `secret.changed`, as when the person clears it in Settings.

use crate::command::grant::CoreGrant;
use crate::permission_items::{ApprovalLevel, LevelOverride, RiskSizes, Size};
use crate::plugin::manifest::Manifest;
use crate::secret_store::SecretStoreStatus;
use crate::secret_store::service::{PluginSecret, SecretService, SecretsSnapshot};
use async_trait::async_trait;
use std::collections::BTreeMap;

/// The security settings as they stand now, for one workspace.
#[derive(Debug, Clone, PartialEq)]
pub struct SecurityNow {
    /// Every level the person has, Papote's four first, without any workspace's changes.
    pub levels: Vec<ApprovalLevel>,
    /// What the workspace changes in each level.
    pub overrides: Vec<LevelOverride>,
    /// The Risk sizes table the person has.
    pub sizes: RiskSizes,
    /// The size each found plugin declares for a tool of its own, by dotted name
    /// (`git.push`): what sizes the tool when no row of the table covers it.
    pub declared: BTreeMap<String, Size>,
    /// Papote's own permissions in the workspace; `None` when the command tools are not
    /// served here.
    pub grant: Option<CoreGrant>,
    /// The secrets' names; `None` when no secret store is wired.
    pub secrets: Option<SecretsNow>,
}

/// The secret store's state and the secrets the found plugins declare. Names only.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SecretsNow {
    /// The store's state.
    pub status: SecretStoreStatus,
    /// Each plugin that declares a secret, in the order found.
    pub plugins: Vec<DeclaredSecrets>,
    /// References the store holds a value for that no found plugin declares
    /// (`secret:mcp/github.token`, a link's; a secret its plugin stopped declaring), sorted.
    pub undeclared: Vec<String>,
}

/// One plugin's declared secrets.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeclaredSecrets {
    /// The plugin's id.
    pub plugin: String,
    /// Its name.
    pub name: String,
    /// In the manifest's order; `set` is `None` while the store is locked.
    pub secrets: Vec<PluginSecret>,
}

impl SecretsNow {
    /// What `kept` (the store's state and the ids that hold a value) says of the secrets
    /// `manifests` declare.
    pub fn of(kept: &SecretsSnapshot, manifests: &[Manifest]) -> Self {
        let held = |plugin: &str, id: &str| {
            kept.set
                .get(plugin)
                .is_some_and(|ids| ids.iter().any(|i| i == id))
        };
        let plugins: Vec<DeclaredSecrets> = manifests
            .iter()
            .filter(|m| !m.permissions.secrets.is_empty())
            .map(|m| DeclaredSecrets {
                plugin: m.id.as_str().to_owned(),
                name: m.name.clone(),
                secrets: m
                    .permissions
                    .secrets
                    .iter()
                    .map(|d| PluginSecret {
                        id: d.id.clone(),
                        label: d.label.clone(),
                        description: d.description.clone(),
                        set: (!kept.status.locked).then(|| held(m.id.as_str(), &d.id)),
                    })
                    .collect(),
            })
            .collect();
        let declared = |owner: &str, id: &str| {
            plugins
                .iter()
                .any(|p| p.plugin == owner && p.secrets.iter().any(|s| s.id == id))
        };
        let undeclared = kept
            .set
            .iter()
            .flat_map(|(owner, ids)| ids.iter().map(move |id| (owner, id)))
            .filter(|(owner, id)| !declared(owner, id))
            .map(|(owner, id)| format!("secret:{owner}/{id}"))
            .collect();
        Self {
            status: kept.status.clone(),
            plugins,
            undeclared,
        }
    }
}

/// Why the secrets are neither listed nor removed by an engine with no [`SecretNames`].
pub const NO_SECRET_STORE: &str = "the secret store is not available here";

/// The secret store as the security tools reach it: names and state to read, one value to
/// remove. There is no way to read a value through it, and none to set one: the person types
/// values in Settings.
#[async_trait]
pub trait SecretNames: Send + Sync {
    /// The store's state and, by owner, the ids that hold a value (none while it is locked).
    async fn kept(&self) -> SecretsSnapshot;

    /// Removes the value of `plugin`'s declared secret `id`, as `secrets.clear` does: saved,
    /// told to every window and to the plugin's running processes. An `Err` is the refusal's
    /// words (the store is locked, the secret is not declared), and nothing changed.
    async fn remove(&self, plugin: &str, id: &str) -> Result<(), String>;
}

#[async_trait]
impl SecretNames for SecretService {
    async fn kept(&self) -> SecretsSnapshot {
        self.snapshot().await
    }

    async fn remove(&self, plugin: &str, id: &str) -> Result<(), String> {
        let cleared = self.clear(plugin, id).await;
        cleared.map(|_| ()).map_err(|e| e.to_string())
    }
}
