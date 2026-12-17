//! The `secrets.*` methods: the secret store for the shell (wiki: Secrets), through the core's
//! [`SecretService`]. The shell sees the store's state and the **names** of the secrets that
//! hold a value, never a value, except in two answers, to the pressing window only:
//! `secrets.reveal`, when the person presses **Show** or **Copy** on a `secret` card, and
//! `secrets.revealSetting`, when they press **Show** on a secret setting of a plugin's settings
//! page (as built 2026-12-10). Each logs the access in Activity, never the value. Every change
//! is published on the topic `secrets`, so every window follows; `secrets.set` and
//! `secrets.clear` also send the plugin's running processes `secret.changed`.
//!
//! | Method | Params | Result |
//! |---|---|---|
//! | `secrets.status` | `{}` | [`SecretStoreStatus`] |
//! | `secrets.unlock` | [`SecretsUnlockParams`] | [`SecretStoreStatus`] |
//! | `secrets.lock` | `{}` | [`SecretStoreStatus`] |
//! | `secrets.setPassword` | [`SecretsSetPasswordParams`] | [`SecretStoreStatus`] |
//! | `secrets.useVault` | [`SecretsUseVaultParams`] | [`SecretStoreStatus`] |
//! | `secrets.list` | [`SecretsListParams`] | [`PluginSecrets`] |
//! | `secrets.set` | [`SecretsSetParams`] | [`PluginSecrets`] |
//! | `secrets.clear` | [`SecretsClearParams`] | [`PluginSecrets`] |
//! | `secrets.reveal` | [`SecretsRevealParams`] | [`SecretsRevealResult`] |
//! | `secrets.revealSetting` | [`SecretsRevealSettingParams`] | [`SecretsRevealResult`] |
//!
//! A refusal is `-32002` with [`SecretsRefusalData`]; an unknown plugin or card `-32001`; a
//! value or a secret id the manifest does not declare `-32602`. `secrets.revealSetting` is
//! gated as a card's press: a plugin not added to the workspace, or whose recorded grant does
//! not declare the id, and a secret with no value are `-32002` `unavailable`; a locked store
//! `-32002` `locked`.

use crate::error_data::{NotFoundData, data};
use crate::methods::App;
use crate::rpc::{RpcError, codes, parse_params, to_json};
use papote_core::engine::RevealError;
use papote_core::ids::{CardId, WorkspaceSlug};
use papote_core::not_found::NotFoundReason;
use papote_core::plugin::activity::{Activity, ActivityInterface, ActivityOutcome};
use papote_core::plugin::names::PluginId;
use papote_core::plugin::secrets::{SecretReadError, SecretSource};
use papote_core::secret_store::service::{SecretService, SecretsError};
use papote_core::secret_store::{SecretStoreError, SecretText, SecretsRefusal};
use papote_core::show_secret::RevealAction;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::sync::{Arc, OnceLock};
use ts_rs::TS;

/// `secrets.unlock` params.
#[derive(Debug, Clone, Deserialize, TS)]
#[serde(deny_unknown_fields)]
#[ts(export)]
pub struct SecretsUnlockParams {
    /// The master password.
    pub password: SecretText,
}

/// `secrets.setPassword` params: sets the master password (from `vault` mode or with no store
/// yet), or changes it (`current` required then).
#[derive(Debug, Clone, Deserialize, TS)]
#[serde(deny_unknown_fields)]
#[ts(export)]
pub struct SecretsSetPasswordParams {
    /// The master password now, when there is one.
    #[serde(default)]
    #[ts(optional)]
    pub current: Option<SecretText>,
    /// The new one, at least 8 characters.
    pub password: SecretText,
}

/// `secrets.useVault` params: moves the key into the OS vault.
#[derive(Debug, Clone, Deserialize, TS)]
#[serde(deny_unknown_fields)]
#[ts(export)]
pub struct SecretsUseVaultParams {
    /// The master password, when the store is locked.
    #[serde(default)]
    #[ts(optional)]
    pub password: Option<SecretText>,
}

/// `secrets.list` params.
#[derive(Debug, Clone, Deserialize, TS)]
#[serde(deny_unknown_fields)]
#[ts(export)]
pub struct SecretsListParams {
    /// The plugin's id.
    pub plugin: String,
}

/// `secrets.set` params: a value for a declared secret (a `"type": "secret"` setting).
#[derive(Debug, Clone, Deserialize, TS)]
#[serde(deny_unknown_fields)]
#[ts(export)]
pub struct SecretsSetParams {
    /// The plugin's id.
    pub plugin: String,
    /// The secret's id, declared in its `permissions.secrets`.
    pub id: String,
    /// The value: not empty, at most 64 KiB.
    pub value: SecretText,
}

/// `secrets.clear` params.
#[derive(Debug, Clone, Deserialize, TS)]
#[serde(deny_unknown_fields)]
#[ts(export)]
pub struct SecretsClearParams {
    /// The plugin's id.
    pub plugin: String,
    /// The secret's id.
    pub id: String,
}

/// `secrets.reveal` params: the person pressed **Show** or **Copy** on a `secret` card.
#[derive(Debug, Clone, Deserialize, TS)]
#[serde(deny_unknown_fields)]
#[ts(export)]
pub struct SecretsRevealParams {
    /// The card.
    pub card: CardId,
    /// Which button.
    pub action: RevealAction,
}

/// `secrets.revealSetting` params: the person pressed **Show** on a `"type": "secret"` setting
/// of a plugin's settings page in a workspace. Only the shell sends it, from the person's
/// press; no agent tool reaches it.
#[derive(Debug, Clone, Deserialize, TS)]
#[serde(deny_unknown_fields)]
#[ts(export)]
pub struct SecretsRevealSettingParams {
    /// The workspace whose plugin settings page it is; the plugin must be added there.
    pub workspace: WorkspaceSlug,
    /// The plugin's id.
    pub plugin: String,
    /// The secret's id: the setting's key, declared in its recorded grant's
    /// `permissions.secrets`.
    pub id: String,
}

/// `secrets.reveal` and `secrets.revealSetting` result: the value, for this window, now. The
/// shell hides it after 30 s (Show) or clears the clipboard after 30 s if unchanged (Copy), and
/// keeps it nowhere.
#[derive(Clone, Serialize, TS)]
#[ts(export)]
pub struct SecretsRevealResult {
    /// The secret's value.
    pub value: SecretText,
}

/// `data` of a `-32002` from a `secrets.*` method.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct SecretsRefusalData {
    /// Why.
    pub reason: SecretsRefusal,
}

fn refused(reason: SecretsRefusal, message: String) -> RpcError {
    RpcError {
        code: codes::CONFLICT,
        message,
        data: data(&SecretsRefusalData { reason }),
    }
}

impl From<SecretStoreError> for RpcError {
    fn from(e: SecretStoreError) -> Self {
        match e.refusal() {
            Some(reason) => refused(reason, e.to_string()),
            None => RpcError::new(codes::INTERNAL, e.to_string()),
        }
    }
}

impl From<SecretsError> for RpcError {
    fn from(e: SecretsError) -> Self {
        match e {
            SecretsError::UnknownPlugin(_) => RpcError {
                code: codes::NOT_FOUND,
                message: e.to_string(),
                data: data(&NotFoundData {
                    reason: NotFoundReason::UnknownPlugin,
                }),
            },
            SecretsError::Invalid(why) => RpcError::new(codes::INVALID_PARAMS, why),
            SecretsError::Store(e) => e.into(),
        }
    }
}

impl From<RevealError> for RpcError {
    fn from(e: RevealError) -> Self {
        match e {
            RevealError::Engine(e) => e.into(),
            RevealError::Locked => refused(SecretsRefusal::Locked, e.to_string()),
            RevealError::Unavailable(why) => refused(SecretsRefusal::Unavailable, why),
        }
    }
}

/// The secret store as the plugin host reads it. The host is made before the
/// [`SecretService`] (which reads the host's manifests), so the service is bound here once it
/// exists; a read before that answers that the store is not open yet.
#[derive(Default)]
pub struct LateSecrets(OnceLock<Arc<SecretService>>);

impl LateSecrets {
    /// Binds the service; a second call changes nothing.
    pub fn bind(&self, service: Arc<SecretService>) {
        let _ = self.0.set(service);
    }

    /// The bound service; refused until [`LateSecrets::bind`].
    fn service(&self) -> Result<&Arc<SecretService>, SecretReadError> {
        self.0
            .get()
            .ok_or_else(|| SecretReadError::Unavailable("the secret store is not open yet".into()))
    }
}

#[async_trait::async_trait]
impl SecretSource for LateSecrets {
    async fn read(
        &self,
        workspace: &WorkspaceSlug,
        plugin: &PluginId,
        id: &str,
    ) -> Result<Option<String>, SecretReadError> {
        self.service()?.read(workspace, plugin, id).await
    }

    async fn is_set(
        &self,
        workspace: &WorkspaceSlug,
        plugin: &PluginId,
        id: &str,
    ) -> Result<bool, SecretReadError> {
        self.service()?.is_set(workspace, plugin, id).await
    }
}

impl App {
    /// `secrets.*` methods; `None` for another method.
    pub(crate) async fn call_secret_method(
        &self,
        method: &str,
        params: Value,
    ) -> Option<Result<Value, RpcError>> {
        let s = &self.secrets;
        Some(match method {
            "secrets.status" => to_json(&s.status().await),
            "secrets.unlock" => self.unlock(params).await,
            "secrets.lock" => match s.lock().await {
                Ok(status) => to_json(&status),
                Err(e) => Err(e.into()),
            },
            "secrets.setPassword" => self.set_password(params).await,
            "secrets.useVault" => self.use_vault(params).await,
            "secrets.list" => self.list_secrets(params).await,
            "secrets.set" => self.set_secret(params).await,
            "secrets.clear" => self.clear_secret(params).await,
            "secrets.reveal" => self.reveal(params).await,
            "secrets.revealSetting" => self.reveal_setting(params).await,
            _ => return None,
        })
    }

    async fn unlock(&self, params: Value) -> Result<Value, RpcError> {
        let p: SecretsUnlockParams = parse_params(params)?;
        let status = self.secrets.unlock(&p.password).await?;
        // The providers' keys saved in the store count as unknown while it is locked.
        self.providers.detect_after_unlock();
        to_json(&status)
    }

    async fn set_password(&self, params: Value) -> Result<Value, RpcError> {
        let p: SecretsSetPasswordParams = parse_params(params)?;
        let status = self
            .secrets
            .set_password(p.current.as_ref(), &p.password)
            .await?;
        to_json(&status)
    }

    async fn use_vault(&self, params: Value) -> Result<Value, RpcError> {
        let p: SecretsUseVaultParams = parse_params(params)?;
        let status = self.secrets.use_vault(p.password.as_ref()).await?;
        // A password given here unlocks a locked store too.
        if p.password.is_some() && !status.locked {
            self.providers.detect_after_unlock();
        }
        to_json(&status)
    }

    async fn list_secrets(&self, params: Value) -> Result<Value, RpcError> {
        let p: SecretsListParams = parse_params(params)?;
        to_json(&self.secrets.plugin_secrets(&p.plugin).await?)
    }

    async fn set_secret(&self, params: Value) -> Result<Value, RpcError> {
        let p: SecretsSetParams = parse_params(params)?;
        to_json(&self.secrets.set(&p.plugin, &p.id, &p.value).await?)
    }

    async fn clear_secret(&self, params: Value) -> Result<Value, RpcError> {
        let p: SecretsClearParams = parse_params(params)?;
        to_json(&self.secrets.clear(&p.plugin, &p.id).await?)
    }

    /// Reads the value for the window that pressed, and logs the access (never the value)
    /// in the workspace's Activity.
    async fn reveal(&self, params: Value) -> Result<Value, RpcError> {
        let p: SecretsRevealParams = parse_params(params)?;
        let revealed = self.engine.reveal_secret(&p.card, p.action).await?;
        self.activity.record(Activity::one(
            revealed.workspace.clone(),
            &revealed.plugin,
            ActivityInterface::Secrets,
            revealed.id.clone(),
            ActivityOutcome::Allowed,
            0,
            Some(p.action.done().to_owned()),
        ));
        to_json(&SecretsRevealResult {
            value: revealed.value,
        })
    }

    /// Reads a secret setting's value for the window that pressed **Show** on the plugin's
    /// settings page, and logs the access (never the value) in the workspace's Activity.
    async fn reveal_setting(&self, params: Value) -> Result<Value, RpcError> {
        let p: SecretsRevealSettingParams = parse_params(params)?;
        // A plugin id that cannot be one names no secret: refused as an unknown secret is.
        let plugin = PluginId::parse(&p.plugin).map_err(|_| {
            RevealError::Unavailable(papote_core::show_secret::UNKNOWN_REFERENCE.into())
        })?;
        let revealed = self
            .engine
            .reveal_setting(&p.workspace, &plugin, &p.id)
            .await?;
        self.activity.record(Activity::one(
            revealed.workspace.clone(),
            &revealed.plugin,
            ActivityInterface::Secrets,
            revealed.id.clone(),
            ActivityOutcome::Allowed,
            0,
            Some(SHOWN_IN_SETTINGS.to_owned()),
        ));
        to_json(&SecretsRevealResult {
            value: revealed.value,
        })
    }
}

/// The Activity reason of a secret setting shown on its plugin's settings page.
pub const SHOWN_IN_SETTINGS: &str = "shown in Settings";
