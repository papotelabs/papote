//! The person's prepared-conversation presets in [`super::MemoryStore`], as the SQLite store
//! keeps them: one row per workspace and preset id.

use super::Tables;
use crate::ids::WorkspaceSlug;
use crate::presets::{PresetChange, PresetId, PresetRows, next_own};
use std::collections::BTreeMap;

impl Tables {
    /// The rows of `slug`, by id.
    pub(super) fn presets_of(&self, slug: &WorkspaceSlug) -> BTreeMap<PresetId, PresetChange> {
        self.presets
            .iter()
            .filter(|((s, _), _)| s == slug)
            .map(|((_, id), c)| (id.clone(), c.clone()))
            .collect()
    }

    /// Applies `rows` to `slug`'s presets; the ids given to `rows.add`.
    pub(super) fn change_presets(
        &mut self,
        slug: &WorkspaceSlug,
        rows: PresetRows,
    ) -> Vec<PresetId> {
        for (id, change) in rows.set {
            self.presets.insert((slug.clone(), id), change);
        }
        let mut n = next_own(self.presets_of(slug).keys());
        let mut added = Vec::with_capacity(rows.add.len());
        for change in rows.add {
            let id = PresetId::own(n);
            n = n.saturating_add(1);
            self.presets.insert((slug.clone(), id.clone()), change);
            added.push(id);
        }
        for id in rows.remove {
            self.presets.remove(&(slug.clone(), id));
        }
        added
    }
}
