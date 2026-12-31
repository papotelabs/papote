//! What a plugin's manifest asks for beyond its grant in a workspace, as the person is asked it
//! (wiki: Plugin runtime › As built: Reload; Updates and distribution). One answer for an
//! installed update, a **Reload**, and a manifest changed on disk between two starts
//! ([`crate::plugin::gateway::PluginGateway::new_asks`]), which `plugin.grantNew` checks what
//! it is given against.
//!
//! Three things keep it from asking what needs no asking: what the person said **Never** to
//! ([`PluginGrant::unblocked`]), what a wider item of Granted already covers, and what the
//! person was shown and said no to ([`GrantItems::dismissed`](super::grant_items::GrantItems)).
//! Nothing here grants anything.

use super::added::PluginGrant;
use super::permissions::Permissions;
use super::reload::ungranted;
use crate::permission_items::legacy::{items_of, permissions_of};
use crate::permission_items::{Item, Kind};
use std::collections::BTreeMap;

/// What `asked` (a manifest's `permissions`) holds beyond `grant`, to list for the person to
/// confirm: [`ungranted`] of what the Blocked list leaves of it, less
///
/// - what an item of Granted covers ([`Item::covers`]: `files.write:${workspace}/.papote`
///   covers `${workspace}/.papote/mockups`, `network:https://*.example.com` each of its
///   hosts). A program is compared by name as [`ungranted`] does (one asked under `always`
///   and granted under `detect` is still new), unless a glob of Granted covers it;
/// - what the person was shown and said no to, the same item exactly: a narrower or wider
///   one is new.
///
/// The person may still say yes to a dismissed item from the plugin's page (**Grant again**).
pub fn asked_beyond(grant: &PluginGrant, asked: &Permissions) -> Permissions {
    let new = ungranted(&grant.unblocked(asked), &grant.permissions);
    let granted = grant.granted_items();
    let dismissed = &grant.items.dismissed;
    without(grant.plugin.as_str(), &new, |item| {
        dismissed.contains(item) || granted.iter().any(|g| covers_asked(g, item))
    })
}

/// Whether the granted item `granted` makes the asked item `asked` no new permission.
fn covers_asked(granted: &Item, asked: &Item) -> bool {
    (asked.kind() != Kind::Program || granted.is_glob()) && granted.covers(asked)
}

/// `p` without the items `drop` says, as [`PluginGrant::unblocked`] leaves them: written back
/// through [`permissions_of`] with `p` as the baseline (a program's version and list, a
/// secret's label). A new tool folder of a program granted already has no item of its own: it
/// stays, unless its program is dropped. `p` itself when nothing is dropped.
fn without(plugin: &str, p: &Permissions, leave_out: impl Fn(&Item) -> bool) -> Permissions {
    let (dropped, kept): (Vec<Item>, Vec<Item>) =
        items_of(plugin, p).into_iter().partition(leave_out);
    if dropped.is_empty() {
        return p.clone();
    }
    let mut out = permissions_of(plugin, &kept, p);
    let gone = |name: &str| {
        (dropped.iter()).any(|d| d.kind() == Kind::Program && d.target().eq_ignore_ascii_case(name))
    };
    let homes: BTreeMap<_, _> = (p.programs.homes.iter().flatten())
        .filter(|(name, _)| !gone(name))
        .map(|(name, homes)| (name.clone(), homes.clone()))
        .collect();
    out.programs.homes = (!homes.is_empty()).then_some(homes);
    out
}

impl PluginGrant {
    /// Records `items` as shown to the person and not granted
    /// ([`GrantItems::dismissed`](super::grant_items::GrantItems)), each once: [`asked_beyond`]
    /// no longer lists them. Grants and blocks nothing. Returns whether the list changed.
    pub fn dismiss(&mut self, items: impl IntoIterator<Item = Item>) -> bool {
        let before = self.items.dismissed.len();
        for item in items {
            if !self.items.dismissed.contains(&item) {
                self.items.dismissed.push(item);
            }
        }
        self.items.dismissed.len() != before
    }
}

#[cfg(test)]
#[path = "new_asks_tests.rs"]
mod tests;
