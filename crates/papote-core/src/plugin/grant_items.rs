//! A plugin's permissions as items (wiki: Permissions and approval levels › 3): the **Granted**
//! and **Blocked** lists a [`PluginGrant`] holds beside the older `permissions` block.
//!
//! The lists are the truth. The block stays as the view the runner's start configuration, the
//! RPCs and the cards read ([`crate::permission_items::legacy`]); every change goes through the
//! methods here, which keep the two together.

use super::added::PluginGrant;
use super::permissions::Permissions;
use crate::permission_items::legacy::{items_of, permissions_of};
use crate::permission_items::{Act, Decision, Item, Kind, Permissions as ItemLists};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use ts_rs::TS;

/// The two lists of a grant. A grant recorded before them has both empty, and reads its Granted
/// list from its `permissions` block ([`PluginGrant::granted_items`]).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct GrantItems {
    /// What its code may reach, with no card.
    #[serde(default)]
    #[ts(type = "string[]")]
    pub granted: Vec<Item>,
    /// What the person said **Never** to: refused at once, with no card.
    #[serde(default)]
    #[ts(type = "string[]")]
    pub blocked: Vec<Item>,
    /// Where each granted item came from, by the item as written. An item with no entry was
    /// requested by the manifest.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    #[ts(
        type = "Record<string, import(\"./GrantOrigin\").GrantOrigin>",
        optional
    )]
    pub origins: BTreeMap<String, GrantOrigin>,
    /// The scopes granted with each account Granted holds (`account:<provider>/<key>`), by the
    /// item as written (design: Connected accounts › 5.2): exactly what the plugin declared
    /// when the person allowed it, all or none. Set and read through
    /// [`PluginGrant::grant_account`] and [`PluginGrant::account_scopes`].
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    #[ts(type = "Record<string, string[]>", optional)]
    pub account_scopes: BTreeMap<String, Vec<String>>,
    /// The items the manifest asked for that the person was shown and said no to for now:
    /// left unticked at **Add** or on an update card, the update card dismissed, or taken out
    /// of Granted on the plugin's page. Neither granted nor blocked (a card may still ask for
    /// one when the plugin tries it); only kept out of what an update, a Reload or a start
    /// lists as new ([`super::new_asks::asked_beyond`]), so the person is not asked again
    /// for what they already answered. Empty in a grant saved before it (all of it is asked
    /// once more). Set through [`PluginGrant::dismiss`].
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[ts(type = "string[]", optional)]
    pub dismissed: Vec<Item>,
}

/// Where a granted item came from (wiki: Permissions and approval levels › 8, A plugin's page):
/// the manifest asked for it, the person added it, or an approval level did during a
/// conversation.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(tag = "by", rename_all = "kebab-case")]
#[ts(export)]
pub enum GrantOrigin {
    /// Requested by the manifest, when the plugin was added or updated.
    Requested,
    /// Added by the person: **Always allow** or **Add and continue** on a card, or a request
    /// they confirmed.
    Person,
    /// Added by an approval level that let it through with no card.
    Level {
        /// The level's id.
        level: String,
        /// The conversation whose tool call it was, when there was one.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[ts(optional)]
        conversation: Option<String>,
    },
}

impl PluginGrant {
    /// The Granted list: the recorded one, or, for a grant recorded before the lists, the items
    /// of its `permissions` block.
    pub fn granted_items(&self) -> Vec<Item> {
        if self.items.granted.is_empty() {
            items_of(self.plugin.as_str(), &self.permissions)
        } else {
            self.items.granted.clone()
        }
    }

    /// The Blocked list.
    pub fn blocked_items(&self) -> &[Item] {
        &self.items.blocked
    }

    /// Granted and Blocked as one value that answers [`ItemLists::decide`].
    pub fn item_lists(&self) -> ItemLists {
        ItemLists {
            granted: self.granted_items(),
            blocked: self.items.blocked.clone(),
        }
    }

    /// What the grant says about `act`: Granted, Blocked, or not listed.
    pub fn decide(&self, act: &Act) -> Decision {
        self.item_lists().decide(act)
    }

    /// Adds `item` to Granted (never twice) as the person's own addition, and refreshes the
    /// `permissions` view. Returns whether the list changed.
    pub fn grant_item(&mut self, item: Item) -> bool {
        self.grant_item_by(item, GrantOrigin::Person)
    }

    /// [`PluginGrant::grant_item`], with where the item came from. An account goes through
    /// [`PluginGrant::grant_account`], with its scopes: one that names no single account (the
    /// request `account:google`, a glob) is never granted, and this answers `false`.
    pub fn grant_item_by(&mut self, item: Item, origin: GrantOrigin) -> bool {
        if item.kind() == Kind::Account && (item.is_glob() || item.is_account_request()) {
            return false;
        }
        let mut granted = self.granted_items();
        if granted.contains(&item) {
            return false;
        }
        self.items.origins.insert(item.to_string(), origin);
        granted.push(item);
        self.set_granted(granted);
        true
    }

    /// [`PluginGrant::grant_item`] for an item `manifest` declares (**Grant again**): the block
    /// is rebuilt with what the manifest declares of it (a program's version constraint and
    /// `homes`, a secret's label), which a **Remove** took out of the grant's own block. What the
    /// grant already holds keeps its entry. Returns whether the list changed.
    pub fn grant_item_declared(&mut self, item: Item, manifest: &Permissions) -> bool {
        let mut granted = self.granted_items();
        if granted.contains(&item) {
            return false;
        }
        self.items
            .origins
            .insert(item.to_string(), GrantOrigin::Person);
        granted.push(item);
        let baseline = declared_over(&self.permissions, manifest);
        self.permissions = permissions_of(self.plugin.as_str(), &granted, &baseline);
        self.items.granted = granted;
        true
    }

    /// Where `item`, which Granted holds, came from: what was recorded, else the manifest.
    pub fn origin_of(&self, item: &Item) -> GrantOrigin {
        self.items
            .origins
            .get(&item.to_string())
            .cloned()
            .unwrap_or(GrantOrigin::Requested)
    }

    /// Takes `item` out of Granted (the same item, not what covers it). Returns whether it was
    /// there.
    pub fn remove_granted(&mut self, item: &Item) -> bool {
        let mut granted = self.granted_items();
        let before = granted.len();
        granted.retain(|i| i != item);
        if granted.len() == before {
            return false;
        }
        self.items.origins.remove(&item.to_string());
        self.items.account_scopes.remove(&item.to_string());
        self.set_granted(granted);
        true
    }

    /// Adds `item` to Blocked (never twice). Returns whether the list changed.
    pub fn block_item(&mut self, item: Item) -> bool {
        // Written first, so a grant read from its block keeps what it grants.
        self.set_granted(self.granted_items());
        if self.items.blocked.contains(&item) {
            return false;
        }
        self.items.blocked.push(item);
        true
    }

    /// Takes `item` out of Blocked. Returns whether it was there.
    pub fn unblock(&mut self, item: &Item) -> bool {
        let before = self.items.blocked.len();
        self.items.blocked.retain(|i| i != item);
        self.items.blocked.len() != before
    }

    /// `asked` without what the Blocked list covers: what an update asks for is not offered
    /// again for what the person said **Never** to (wiki: Permissions and approval levels › 3,
    /// Adding and updating).
    pub fn unblocked(&self, asked: &Permissions) -> Permissions {
        if self.items.blocked.is_empty() {
            return asked.clone();
        }
        let id = self.plugin.as_str();
        let blocked = ItemLists {
            granted: Vec::new(),
            blocked: self.items.blocked.clone(),
        };
        let kept: Vec<Item> = items_of(id, asked)
            .into_iter()
            .filter(|item| {
                Act::new(item.clone()).map_or(true, |act| blocked.decide(&act) != Decision::Blocked)
            })
            .collect();
        permissions_of(id, &kept, asked)
    }

    /// Records `granted` and refreshes the `permissions` view from it.
    pub(super) fn set_granted(&mut self, granted: Vec<Item>) {
        self.permissions = permissions_of(self.plugin.as_str(), &granted, &self.permissions);
        self.items.granted = granted;
    }

    /// Replaces the `permissions` block with `new`, as an older writer (a revoke, a grant of
    /// what an update asks) does: the items it takes out leave Granted and the ones it adds
    /// join it; the items of Granted the block cannot say stay.
    pub fn replace_permissions(&mut self, new: Permissions) {
        let id = self.plugin.as_str().to_owned();
        let before = items_of(&id, &self.permissions);
        let after = items_of(&id, &new);
        let mut granted = self.granted_items();
        let gone: Vec<&Item> = before.iter().filter(|i| !after.contains(i)).collect();
        for item in gone {
            self.items.origins.remove(&item.to_string());
        }
        granted.retain(|i| !before.contains(i) || after.contains(i));
        for item in after {
            if !granted.contains(&item) {
                self.items
                    .origins
                    .insert(item.to_string(), GrantOrigin::Person);
                granted.push(item);
            }
        }
        self.items.granted = granted;
        self.permissions = new;
    }
}

/// `current`, with the entries `declared` has for programs and secrets it lacks, and the
/// `homes` of programs it lacks: what [`permissions_of`] reads to write a program back as the
/// manifest wrote it.
fn declared_over(current: &Permissions, declared: &Permissions) -> Permissions {
    use crate::plugin::permissions::parse_program;
    let mut out = current.clone();
    let name_of = |e: &String| parse_program(e).map(|p| p.name).ok();
    let known = |out: &Permissions, name: &Option<String>| {
        out.programs
            .always
            .iter()
            .chain(&out.programs.detect)
            .any(|e| name_of(e) == *name)
    };
    for entry in &declared.programs.always {
        if !known(&out, &name_of(entry)) {
            out.programs.always.push(entry.clone());
        }
    }
    for entry in &declared.programs.detect {
        if !known(&out, &name_of(entry)) {
            out.programs.detect.push(entry.clone());
        }
    }
    if let Some(homes) = &declared.programs.homes {
        let mine = out.programs.homes.get_or_insert_with(BTreeMap::new);
        for (name, folders) in homes {
            mine.entry(name.clone()).or_insert_with(|| folders.clone());
        }
    }
    for secret in &declared.secrets {
        if !out.secrets.iter().any(|s| s.id == secret.id) {
            out.secrets.push(secret.clone());
        }
    }
    out
}

#[cfg(test)]
#[path = "grant_items_tests.rs"]
mod tests;
