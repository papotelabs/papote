//! The accounts of a plugin's grant (design: Connected accounts › 5.2): each one an item
//! `account:<provider>/<key>` of the Granted list with the scopes granted with it
//! ([`GrantItems::account_scopes`](super::grant_items::GrantItems::account_scopes)), the two
//! kept together by the methods here.

use super::added::PluginGrant;
use super::grant_items::GrantOrigin;
use crate::permission_items::account::AccountGrant;
use crate::permission_items::{Item, Kind};

impl PluginGrant {
    /// Grants the account `item` (`account:<provider>/<key>`, one account) with exactly
    /// `scopes`, as the person allowed them all (design § 10 Q3): scopes recorded before are
    /// replaced, never merged. Returns whether the grant changed.
    ///
    /// # Errors
    /// A sentence when `item` is not one account: another kind, a glob, or the request
    /// `account:<provider>`, which names none.
    pub fn grant_account(
        &mut self,
        item: Item,
        scopes: Vec<String>,
        origin: GrantOrigin,
    ) -> Result<bool, String> {
        if item.kind() != Kind::Account || item.is_glob() || item.is_account_request() {
            return Err(format!(
                "{item} is not one account: a grant names `account:<provider>/<account>`"
            ));
        }
        let key = item.to_string();
        let mut granted = self.granted_items();
        let added = !granted.contains(&item);
        let rescoped = self.items.account_scopes.get(&key) != Some(&scopes);
        if !added && !rescoped {
            return Ok(false);
        }
        if added {
            granted.push(item);
        }
        self.set_granted(granted);
        self.items.origins.insert(key.clone(), origin);
        self.items.account_scopes.insert(key, scopes);
        Ok(true)
    }

    /// The scopes recorded with the granted account `item`; empty when it is not granted or was
    /// granted with none.
    pub fn account_scopes(&self, item: &Item) -> Vec<String> {
        self.items
            .account_scopes
            .get(&item.to_string())
            .cloned()
            .unwrap_or_default()
    }

    /// Every account Granted holds, with its scopes, in the list's order.
    pub fn account_grants(&self) -> Vec<AccountGrant> {
        self.granted_items()
            .into_iter()
            .filter(|i| i.kind() == Kind::Account)
            .map(|item| {
                let scopes = self.account_scopes(&item);
                AccountGrant { item, scopes }
            })
            .collect()
    }

    /// The granted account items of `provider` and `key` (the account signed out): what
    /// [`PluginGrant::remove_granted`] takes out to forget it.
    pub fn granted_account(&self, provider: &str, key: &str) -> Option<Item> {
        self.granted_items().into_iter().find(|i| {
            i.account_parts()
                .is_some_and(|(p, k)| p == provider && k == Some(key))
        })
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)] // a broken test setup panics: that is a failing test
mod tests {
    use super::*;
    use crate::permission_items::{Act, Decision};
    use crate::plugin::grant_items::GrantItems;
    use crate::plugin::manifest::BackendKind;
    use crate::plugin::names::PluginId;
    use crate::plugin::permissions::Permissions;
    use crate::time::Timestamp;
    use std::collections::BTreeMap;

    fn grant() -> PluginGrant {
        PluginGrant {
            plugin: PluginId::parse("mail").unwrap(),
            version: "1.0.0".into(),
            items: GrantItems::default(),
            permissions: Permissions::default(),
            program_paths: BTreeMap::new(),
            program_checks: Vec::new(),
            backend: BackendKind::Wasm,
            component_sha256: Some("00".into()),
            pins_updates: true,
            added_at: Timestamp(0),
            allowed_tools: Default::default(),
            power: false,
            place: None,
        }
    }

    fn item(text: &str) -> Item {
        Item::parse(text).unwrap()
    }

    fn scopes(list: &[&str]) -> Vec<String> {
        list.iter().map(|s| (*s).to_owned()).collect()
    }

    #[test]
    fn an_account_is_granted_with_exactly_its_scopes() {
        let mut g = grant();
        let me = item("account:google/me@gmail.com");
        let read = scopes(&["gmail.readonly"]);
        assert_eq!(
            g.grant_account(me.clone(), read.clone(), GrantOrigin::Person),
            Ok(true)
        );
        assert_eq!(
            g.grant_account(me.clone(), read.clone(), GrantOrigin::Person),
            Ok(false)
        );
        assert_eq!(g.decide(&Act::new(me.clone()).unwrap()), Decision::Granted);
        assert_eq!(g.account_scopes(&me), read);
        assert!(
            g.permissions == Permissions::default(),
            "the block cannot say it"
        );
        // Asked again with other scopes, the grant covers those, not the union.
        let send = scopes(&["gmail.send"]);
        assert_eq!(
            g.grant_account(me.clone(), send.clone(), GrantOrigin::Person),
            Ok(true)
        );
        assert_eq!(g.account_scopes(&me), send);
        assert_eq!(g.granted_items(), std::slice::from_ref(&me), "granted once");
        assert_eq!(
            g.account_grants(),
            [AccountGrant {
                item: me.clone(),
                scopes: send
            }]
        );
        // The older writer keeps it: the block never held it.
        g.replace_permissions(Permissions::default());
        assert_eq!(g.account_grants().len(), 1);
        assert_eq!(
            g.granted_account("google", "me@gmail.com"),
            Some(me.clone())
        );
        assert!(g.remove_granted(&me));
        assert!(g.account_scopes(&me).is_empty() && g.items.account_scopes.is_empty());
    }

    #[test]
    fn only_one_account_is_ever_granted() {
        let mut g = grant();
        for bad in [
            "account:google",
            "account:google/*",
            "network:https://x.example",
        ] {
            assert!(
                g.grant_account(item(bad), Vec::new(), GrantOrigin::Person)
                    .is_err()
            );
        }
        assert!(!g.grant_item(item("account:google")));
        assert!(!g.grant_item(item("account:*")));
        assert!(g.granted_items().is_empty());
    }

    #[test]
    fn a_record_with_account_scopes_reads_back() {
        let mut g = grant();
        let me = item("account:microsoft/me@contoso.com");
        g.grant_account(me.clone(), scopes(&["Mail.Read"]), GrantOrigin::Person)
            .unwrap();
        let json = serde_json::to_value(&g).unwrap();
        assert_eq!(
            json["items"]["accountScopes"]["account:microsoft/me@contoso.com"],
            serde_json::json!(["Mail.Read"])
        );
        let back: PluginGrant = serde_json::from_value(json).unwrap();
        assert_eq!(back.account_scopes(&me), ["Mail.Read"]);
        let plain = serde_json::to_value(grant()).unwrap();
        assert!(plain["items"].get("accountScopes").is_none());
    }
}
