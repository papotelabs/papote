//! `secret.read` (wiki: Secrets › How a plugin uses one; Plugin sandbox › `papote:secrets`),
//! answered with one set of rules for a wasm plugin's runner and a native (power) plugin's
//! backend:
//! - params `{ "id": <secret id> }`, result `{ "value": <text> }`; a missing id is `-32602`;
//! - a secret the plugin's recorded grant does not declare is refused `-32001` with the core's
//!   words ([`SecretRefusal::Undeclared`]), before anything is read; one its manifest stopped
//!   declaring reads as not set (the [`papote_core::secret_store::service::SecretService`]'s
//!   rule), and a secret with no value is refused `-32001` [`SecretRefusal::NotSet`];
//! - a locked store is refused `-32001` with its own words ([`SecretRefusal::Locked`]), never
//!   "not set"; the source raises the locked notice, and the read is counted in the slot's
//!   [`LockedReads`], so a tool call that fails after it is marked `secretStoreLocked`.
//!
//! What differs is who logs it. A runner reports each read itself (its `activity`
//! notification, which the host relays to Activity), so the host only writes it to stderr. A
//! native backend reports nothing: the host logs each of its reads in Activity
//! (`interface: "secrets"`, the id as target; `allowed`, `refused` for an undeclared id,
//! `failed` with the refusal's words otherwise), never the value. A native refusal is not
//! marked `notGranted`: its permissions are recorded, not enforced, so no card offers a grant.
//!
//! As built (2026-12-10): a native backend's declared secrets are read from its recorded grant
//! in its workspace at each request (widened by what **Allow once** lends, which a native
//! backend, never asking, is not lent), so an update of the grant applies to the next read.
//! Its read is not tied to the message it serves: Activity's `inToolCall` stays `false`.

use crate::host::{Inner, Slot};
use crate::requests::{Answer, LockedReads};
use crate::rpc_codes::{INVALID_PARAMS, REFUSED};
use crate::sandbox::Secrets;
use papote_core::ids::WorkspaceSlug;
use papote_core::plugin::activity::{Activity, ActivityInterface, ActivityOutcome};
use papote_core::plugin::names::PluginId;
use papote_core::plugin::secrets::{SecretReadError, SecretRefusal, check_declared};
use serde_json::{Value, json};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

/// The secret ids a native plugin's process is answered for, read at each request: those its
/// recorded grant in its workspace declares; none once the host is gone or the plugin removed.
pub(crate) type DeclaredNow = Arc<dyn Fn() -> Vec<String> + Send + Sync>;

/// Where the host logs a native plugin's read: Activity, through the host's sink.
pub(crate) type LogActivity = Arc<dyn Fn(Activity) + Send + Sync>;

/// The `id` of a `secret.read`'s params.
pub(crate) fn id_param(params: &Value) -> Result<&str, (i64, String)> {
    params
        .get("id")
        .and_then(Value::as_str)
        .ok_or_else(|| (INVALID_PARAMS, "secret.read needs an id".into()))
}

/// The value of `plugin`'s secret `id` in `ws`, read from `secrets` when `declared` holds it;
/// a read answered locked is counted in `locked`.
pub(crate) async fn lookup(
    secrets: &Secrets,
    ws: &WorkspaceSlug,
    plugin: &PluginId,
    declared: &[String],
    id: &str,
    locked: &AtomicU64,
) -> Result<String, SecretRefusal> {
    check_declared(id, declared)?;
    match secrets.0.read(ws, plugin, id).await {
        Ok(Some(value)) => Ok(value),
        Ok(None) => Err(SecretRefusal::NotSet(id.to_owned())),
        // Locked is not "not set": the plugin and the person are told to unlock.
        Err(SecretReadError::Locked) => {
            locked.fetch_add(1, Ordering::SeqCst);
            Err(SecretRefusal::Locked(id.to_owned()))
        }
        Err(SecretReadError::Unavailable(why)) => Err(SecretRefusal::Unavailable {
            id: id.to_owned(),
            why,
        }),
    }
}

/// `found` as the process is answered, written to stderr (never the value).
fn answer(
    found: Result<String, SecretRefusal>,
    ws: &WorkspaceSlug,
    plugin: &PluginId,
    id: &str,
) -> Answer {
    match found {
        Ok(value) => {
            eprintln!("papote-server: plugin {plugin} in {ws} read its secret {id:?}");
            Ok(json!({ "value": value }))
        }
        Err(e) => {
            eprintln!("papote-server: plugin {plugin} in {ws}: secret {id:?} refused: {e}");
            Err((REFUSED, e.to_string()))
        }
    }
}

/// A runner's `secret.read` of `id`, among its `declared` secrets (it logs the read itself).
pub(crate) async fn read(
    secrets: &Secrets,
    ws: &WorkspaceSlug,
    plugin: &PluginId,
    declared: &[String],
    id: &str,
    locked: &AtomicU64,
) -> Answer {
    let found = lookup(secrets, ws, plugin, declared, id, locked).await;
    answer(found, ws, plugin, id)
}

/// What answers a native plugin's `secret.read`, its plugin and workspace fixed when made, so
/// it can only ever read its own.
#[derive(Clone)]
pub(crate) struct NativeSecrets {
    /// Where values are read: the core's store, through [`crate::Sandbox::secrets`].
    pub secrets: Secrets,
    /// Its workspace.
    pub ws: WorkspaceSlug,
    /// Its plugin.
    pub plugin: PluginId,
    /// Its declared secrets now.
    pub declared: DeclaredNow,
    /// Its reads answered "locked" (the slot's, which a tool call compares).
    pub locked: LockedReads,
    /// Where each read is logged.
    pub log: LogActivity,
}

impl NativeSecrets {
    /// `plugin` in `ws` with no store and no declared secret, its reads logged nowhere: for the
    /// tests of the other native requests.
    #[cfg(test)]
    pub(crate) fn none(ws: WorkspaceSlug, plugin: PluginId) -> Self {
        Self {
            secrets: Secrets::default(),
            ws,
            plugin,
            declared: Arc::new(Vec::new),
            locked: LockedReads::default(),
            log: Arc::new(|_| {}),
        }
    }
}

/// A native plugin's `secret.read` with `params`: answered as a runner's is, and logged in
/// Activity by the host.
pub(crate) async fn native_read(access: NativeSecrets, params: Value) -> Answer {
    let id = id_param(&params)?.to_owned();
    let declared = (access.declared)();
    let (ws, plugin) = (&access.ws, &access.plugin);
    let found = lookup(&access.secrets, ws, plugin, &declared, &id, &access.locked).await;
    let (outcome, reason) = match &found {
        Ok(_) => (ActivityOutcome::Allowed, None),
        Err(e @ SecretRefusal::Undeclared(_)) => (ActivityOutcome::Refused, Some(e.to_string())),
        Err(e) => (ActivityOutcome::Failed, Some(e.to_string())),
    };
    let activity = Activity::one(
        ws.clone(),
        plugin,
        ActivityInterface::Secrets,
        id.clone(),
        outcome,
        0,
        reason,
    );
    (access.log)(activity);
    answer(found, ws, plugin, &id)
}

impl Inner {
    /// What answers the `secret.read` of `slot`'s process when it is a native plugin's: the
    /// sandbox's secret source (none without a sandbox: every secret then reads as not set),
    /// the secrets its grant declares at each request, the slot's locked count, and Activity
    /// through the host's sink.
    pub(crate) fn native_secrets(&self, slot: &Slot) -> NativeSecrets {
        let (ws, plugin) = (slot.ws.clone(), slot.manifest.id.clone());
        let declared: DeclaredNow = {
            let (me, ws, plugin) = (self.me.clone(), ws.clone(), plugin.clone());
            Arc::new(move || {
                me.upgrade()
                    .map(|inner| inner.granted_secrets(&ws, plugin.as_str()))
                    .unwrap_or_default()
            })
        };
        let sink = self.sink.clone();
        NativeSecrets {
            secrets: self
                .sandbox
                .as_ref()
                .map(|s| s.secrets.clone())
                .unwrap_or_default(),
            ws,
            plugin,
            declared,
            locked: slot.locked_reads.clone(),
            log: Arc::new(move |activity| sink.plugin_activity(activity)),
        }
    }

    /// The secret ids `plugin`'s grant in `ws` declares, widened by what is lent there; none
    /// when it is not added.
    pub(crate) fn granted_secrets(&self, ws: &WorkspaceSlug, plugin: &str) -> Vec<String> {
        self.widened_grant(ws, plugin)
            .map(|g| g.permissions.secrets.into_iter().map(|s| s.id).collect())
            .unwrap_or_default()
    }
}

#[cfg(test)]
#[path = "requests_secret_tests.rs"]
mod tests;
