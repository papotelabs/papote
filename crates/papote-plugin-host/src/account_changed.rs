//! `account.changed` (design: Connected accounts › 4.2, 4.7, 5.5): when a connected account's
//! status changes, or it is being signed out, each running process whose recorded grant in its
//! workspace holds `account:<provider>/<key>` is sent `account.changed { account, status }`,
//! never a token. A wasm plugin's runner hands it to the component like every core message but
//! `grant.update`. Nothing starts: a process not running reads the account at its next use.
//!
//! A sign-out tells the processes before it removes the grants (the core's `SigningOut` news),
//! since nothing names who held the account afterwards.

use crate::host::{Inner, Slot, lock, running};
use papote_core::plugin::accounts::{ACCOUNT_CHANGED, AccountChangedParams, PluginAccountStatus};
use std::sync::Arc;

impl Inner {
    /// Tells the running processes granted the account `target` (`<provider>/<key>`) that its
    /// status is now `status`.
    pub(crate) fn account_changed(&self, target: &str, status: PluginAccountStatus) {
        let params = AccountChangedParams {
            account: target.to_owned(),
            status,
        };
        let params = match serde_json::to_value(&params) {
            Ok(params) => params,
            Err(e) => {
                eprintln!("papote-server: {ACCOUNT_CHANGED} not sent: {e}");
                return;
            }
        };
        let item = format!("account:{target}");
        // Collected first: `added` is never locked while `slots` is held by this path.
        let slots: Vec<Arc<Slot>> = lock(&self.slots).values().cloned().collect();
        for slot in slots {
            let granted = self
                .widened_grant(&slot.ws, slot.manifest.id.as_str())
                .is_some_and(|g| g.granted_items().iter().any(|i| i.to_string() == item));
            if !granted {
                continue;
            }
            if let Some(client) = running(&slot) {
                client.notify(ACCOUNT_CHANGED, params.clone());
            }
        }
    }
}
