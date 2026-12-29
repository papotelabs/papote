//! The host's one checkpoint for whose code a grant runs: a grant is in force only for the copy
//! of its plugin it was given to ([`papote_core::plugin::grant_place::fits`]). Another copy that
//! took the id (a saved folder in place of a removed one, an installed one in place of a local
//! one) finds its grant **held back**: [`Inner::grant_in`] answers none, so it gets no slot,
//! starts no process and offers nothing, and its view says why
//! ([`papote_core::plugin::grant_place::held_back_reason`]). Listing and removing it read the
//! grant as stored ([`Inner::stored_grant_in`]).

use crate::host::{Inner, read};
use papote_core::ids::WorkspaceSlug;
use papote_core::plugin::added::PluginGrant;
use papote_core::plugin::grant_place::{self, GrantPlace};
use std::collections::HashMap;

impl Inner {
    /// Where the copy of `plugin` in the catalogue now lives; `None` when no folder holds it.
    pub(crate) fn place_of(&self, plugin: &str) -> Option<GrantPlace> {
        read(&self.catalog).place_of(plugin)
    }

    /// Why `grant` is held back now, in the words the person reads; `None` when it is in
    /// force. Takes the catalogue's read lock: callable with `added` held, never with the
    /// catalogue's write lock held.
    pub(crate) fn held_back(&self, grant: &PluginGrant) -> Option<String> {
        let now = self.place_of(grant.plugin.as_str());
        grant_place::held_back(grant, now.as_ref())
    }

    /// The grant of `key` in `ws` within `added` (the locked map), in force or held back: for
    /// listing and removing it, never for running the plugin.
    pub(crate) fn stored_grant_in<'a>(
        &self,
        added: &'a HashMap<WorkspaceSlug, Vec<PluginGrant>>,
        ws: &WorkspaceSlug,
        key: &str,
    ) -> Option<&'a PluginGrant> {
        added.get(ws)?.iter().find(|g| g.plugin.as_str() == key)
    }

    /// The grant of `key` in `ws` within `added` (the locked map) when it is in force: `None`
    /// when not added there, or held back ([`Inner::held_back`]). Every reader that makes the
    /// plugin act goes through it.
    pub fn grant_in<'a>(
        &self,
        added: &'a HashMap<WorkspaceSlug, Vec<PluginGrant>>,
        ws: &WorkspaceSlug,
        key: &str,
    ) -> Option<&'a PluginGrant> {
        let grant = self.stored_grant_in(added, ws, key)?;
        self.held_back(grant).is_none().then_some(grant)
    }

    /// Why `key` has no grant in force in `ws`: held back (and why), or not added there.
    pub(crate) fn why_not_in_force(&self, ws: &WorkspaceSlug, key: &str) -> String {
        let added = crate::host::lock(&self.added);
        match self.stored_grant_in(&added, ws, key) {
            Some(grant) => self
                .held_back(grant)
                .map_or_else(|| "it is not added to this workspace".into(), |why| why),
            None => "it is not added to this workspace".into(),
        }
    }

    /// The grants of `ws` in `added` that are in force, in order.
    pub(crate) fn in_force_in(
        &self,
        added: &HashMap<WorkspaceSlug, Vec<PluginGrant>>,
        ws: &WorkspaceSlug,
    ) -> Vec<PluginGrant> {
        (added.get(ws).map(Vec::as_slice).unwrap_or_default().iter())
            .filter(|g| self.held_back(g).is_none())
            .cloned()
            .collect()
    }
}

#[cfg(test)]
#[path = "held_back_tests.rs"]
mod tests;
