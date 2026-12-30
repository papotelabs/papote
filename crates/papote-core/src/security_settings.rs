//! The security settings as `papote.get_security_settings` and `papote.set_security_settings`
//! read them ([`crate::security_settings_tool`]): the workspace's approval levels and Always
//! deny list (or the template's), the Risk sizes table and the names of the secrets. Never a
//! secret's value: nothing here can hold one. Papote keeps no permissions of its own: its tools
//! are judged by the levels and Always deny alone.
//!
//! The engine keeps the levels and the sizes itself. The secret store is the
//! server's ([`crate::secret_store::service::SecretService`]), reached through
//! [`SecretNames`]: its names and state, and the removal of one value over the code of
//! `secrets.clear`, so every window follows on the topic `secrets` and the plugin's running
//! processes hear `secret.changed`, as when the person clears it in Settings.

use crate::permission_items::{ApprovalLevel, Item, RiskSizes, Size};
use crate::plugin::manifest::Manifest;
use crate::secret_store::SecretStoreStatus;
use crate::secret_store::service::{PluginSecret, SecretService, SecretsError, SecretsSnapshot};
use crate::security_settings_tool::LevelsTarget;
use async_trait::async_trait;
use std::collections::BTreeMap;

/// The security settings as they stand now, for one workspace.
#[derive(Debug, Clone, PartialEq)]
pub struct SecurityNow {
    /// Whose levels and Always deny list these are: the workspace's, or the template's.
    pub target: LevelsTarget,
    /// Every level of the target, Papote's four first.
    pub levels: Vec<ApprovalLevel>,
    /// The target's Always deny list, in order.
    pub always_deny: Vec<Item>,
    /// The Risk sizes table the person has.
    pub sizes: RiskSizes,
    /// The size each found plugin declares for a tool of its own, by dotted name
    /// (`git.push`): what sizes the tool when no row of the table covers it.
    pub declared: BTreeMap<String, Size>,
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
    /// Why which secrets hold a value is not known although the store is open: reading its
    /// keys failed. Every secret's `set` is then `None`, as while locked: a failed read is no
    /// proof that a secret is unset.
    pub unread: Option<String>,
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
    /// What `kept` ([`SecretNames::kept`]) says of the secrets `manifests` declare: whether
    /// each holds a value is known only from an open store whose keys were read.
    pub fn of(kept: &Kept, manifests: &[Manifest]) -> Self {
        match kept {
            Ok(snapshot) => Self::read(&snapshot.status, Some(&snapshot.set), None, manifests),
            Err((status, why)) => Self::read(status, None, Some(why.clone()), manifests),
        }
    }

    /// `set` is `None` when the keys could not be read (`unread` says why).
    fn read(
        status: &SecretStoreStatus,
        set: Option<&BTreeMap<String, Vec<String>>>,
        unread: Option<String>,
        manifests: &[Manifest],
    ) -> Self {
        let set = set.filter(|_| !status.locked);
        let held = |plugin: &str, id: &str| {
            set.map(|set| {
                set.get(plugin)
                    .is_some_and(|ids| ids.iter().any(|i| i == id))
            })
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
                        set: held(m.id.as_str(), &d.id),
                    })
                    .collect(),
            })
            .collect();
        let declared = |owner: &str, id: &str| {
            plugins
                .iter()
                .any(|p| p.plugin == owner && p.secrets.iter().any(|s| s.id == id))
        };
        let undeclared = set
            .into_iter()
            .flatten()
            .flat_map(|(owner, ids)| ids.iter().map(move |id| (owner, id)))
            .filter(|(owner, id)| !declared(owner, id))
            .map(|(owner, id)| format!("secret:{owner}/{id}"))
            .collect();
        Self {
            status: status.clone(),
            plugins,
            undeclared,
            unread,
        }
    }
}

/// What [`SecretNames::kept`] answers: the store's state and the ids that hold a value, or
/// the state and why the ids could not be read although the store is open.
pub type Kept = Result<SecretsSnapshot, (SecretStoreStatus, String)>;

/// Why the secrets are neither listed nor removed by an engine with no [`SecretNames`].
pub const NO_SECRET_STORE: &str = "the secret store is not available here";

/// The secret store as the security tools reach it: names and state to read, one value to
/// remove. There is no way to read a value through it, and none to set one: the person types
/// values in Settings.
#[async_trait]
pub trait SecretNames: Send + Sync {
    /// The store's state and, by owner, the ids that hold a value (none while it is locked);
    /// `Err` when the ids could not be read on an open store, which proves nothing unset.
    async fn kept(&self) -> Kept;

    /// Removes the value of `plugin`'s declared secret `id`, as `secrets.clear` does: saved,
    /// told to every window and to the plugin's running processes. `Ok` once the removal is
    /// saved, with no read after it that could fail: `Ok(Some(words))` when it is saved but not
    /// yet sure to survive a power cut, the words to report with the change. An `Err` is the
    /// refusal's words (the store is locked, the secret is not declared), and nothing changed.
    async fn remove(&self, plugin: &str, id: &str) -> Result<Option<String>, String>;
}

#[async_trait]
impl SecretNames for SecretService {
    async fn kept(&self) -> Kept {
        self.names()
            .await
            .map_err(|(status, e)| (status, e.to_string()))
    }

    async fn remove(&self, plugin: &str, id: &str) -> Result<Option<String>, String> {
        match self.remove_value(plugin, id).await {
            Ok(()) => Ok(None),
            Err(SecretsError::Store(e)) if e.was_saved() => Ok(Some(e.to_string())),
            Err(e) => Err(e.to_string()),
        }
    }
}
