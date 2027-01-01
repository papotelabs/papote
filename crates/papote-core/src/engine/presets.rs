//! Settings › Prepared conversations: the person's presets in a workspace (wiki: Prepared
//! conversations, The person's presets). Each change is checked whole before anything is
//! written, then published at `["prepared", id]` on the workspace's topic (`null` when a row
//! goes), so every window on that workspace follows it. Each answers the merged list.

use super::{Engine, EngineError};
use crate::conversation::Workspace;
use crate::ids::WorkspaceSlug;
use crate::path;
use crate::plugin::prepared::{env_refusal, template_info};
use crate::plugin::slots::MenuEntry;
use crate::presets::merge::{PreparedPreset, PresetList, merge, narrow, plugin_presets};
use crate::presets::upgrade::rows_to_upgrade;
use crate::presets::{
    MAX_CHANGE, MAX_OWN, PresetChange, PresetEdit, PresetId, PresetRows, check_override, check_own,
    check_place_row,
};
use crate::view::{PatchOp, Topic};
use std::collections::{BTreeMap, BTreeSet};

impl Engine {
    /// The presets of workspace `slug`: its plugins' with the person's changes, then the
    /// person's own, each flagged with what of its setup the workspace lacks; and the changes
    /// whose plugin is gone. The slug must exist.
    pub async fn prepared_list(&self, slug: &WorkspaceSlug) -> Result<PresetList, EngineError> {
        self.workspace(slug).await?;
        let saved = self.saved_presets(slug).await?;
        self.merged(slug, &saved).await
    }

    /// Preset `id` of workspace `slug` as the list shows it (the person's changes applied),
    /// with the workspace. [`EngineError::Invalid`] when the workspace has no such preset.
    pub async fn prepared_preset(
        &self,
        slug: &WorkspaceSlug,
        id: &PresetId,
    ) -> Result<(PreparedPreset, Workspace), EngineError> {
        let workspace = self.workspace(slug).await?;
        let saved = self.saved_presets(slug).await?;
        let preset = self
            .merged(slug, &saved)
            .await?
            .presets
            .into_iter()
            .find(|p| &p.id == id)
            .ok_or_else(|| EngineError::Invalid(format!("no preset {id} in this workspace")))?;
        Ok((preset, workspace))
    }

    /// The workspace's stored rows, rewritten first when any is still in the old form (a single
    /// `place`, a `{fact}` template): see [`rows_to_upgrade`]. Idempotent, and a no-op once
    /// every row is upgraded.
    pub(super) async fn saved_presets(
        &self,
        slug: &WorkspaceSlug,
    ) -> Result<BTreeMap<PresetId, PresetChange>, EngineError> {
        let saved = self.ports.store.prepared_presets(slug).await?;
        if rows_to_upgrade(&saved).is_empty() {
            return Ok(saved);
        }
        let _edit = self.edit_workspace(slug).await;
        self.upgrade_stored(slug).await
    }

    /// [`Engine::saved_presets`] for a caller that holds the workspace's edit lock.
    async fn upgrade_stored(
        &self,
        slug: &WorkspaceSlug,
    ) -> Result<BTreeMap<PresetId, PresetChange>, EngineError> {
        let saved = self.ports.store.prepared_presets(slug).await?;
        let set = rows_to_upgrade(&saved);
        if set.is_empty() {
            return Ok(saved);
        }
        let rows = PresetRows {
            set,
            ..PresetRows::default()
        };
        self.ports.store.change_prepared_presets(slug, rows).await?;
        Ok(self.ports.store.prepared_presets(slug).await?)
    }

    /// Adds, replaces or changes presets of workspace `slug`, all or none: an edit without
    /// `id` adds a preset of the person's own; `own.<n>` replaces that one; `<plugin>.<entry>`
    /// sets the person's change of a preset a plugin of the workspace ships, kept only in the
    /// fields that differ from it (a change left with nothing is removed). A malformed edit, an
    /// id named twice or not found, or more than [`MAX_OWN`] own presets is
    /// [`EngineError::Invalid`]. A setup naming what the workspace lacks is kept, and flagged
    /// in the list. Answers the list and the ids given to the added presets, in order.
    pub async fn set_prepared(
        &self,
        slug: &WorkspaceSlug,
        edits: Vec<PresetEdit>,
    ) -> Result<(PresetList, Vec<PresetId>), EngineError> {
        let _edit = self.edit_workspace(slug).await;
        let planned = self.plan_prepared(slug, edits).await?;
        self.write(slug, planned.rows).await
    }

    /// The rows [`Engine::set_prepared`] would write for `edits`, with every check it makes
    /// and the same errors, and the rows saved now; nothing is written. `papote.set_prepared`
    /// plans a call before its card, so a refused one shows none. The caller holds the
    /// workspace's edit lock ([`Engine::edit_workspace`]): the old rows may be rewritten.
    pub(super) async fn plan_prepared(
        &self,
        slug: &WorkspaceSlug,
        edits: Vec<PresetEdit>,
    ) -> Result<PlannedPresets, EngineError> {
        self.workspace(slug).await?;
        check_count(edits.len())?;
        let saved = self.upgrade_stored(slug).await?;
        let plugins = self.ports.plugins.snapshot(slug);
        let shipped = plugin_presets(&plugins);
        let mut plan = EditPlan {
            saved: &saved,
            shipped: &shipped,
            rows: PresetRows::default(),
            named: BTreeSet::new(),
        };
        for (i, edit) in edits.into_iter().enumerate() {
            plan.take(edit)
                .map_err(|e| EngineError::Invalid(format!("presets[{i}]: {e}")))?;
        }
        let rows = plan.rows;
        let own = saved.keys().filter(|id| id.own_number().is_some()).count();
        if own + rows.add.len() > MAX_OWN {
            return Err(EngineError::Invalid(format!(
                "at most {MAX_OWN} presets of your own in a workspace"
            )));
        }
        Ok(PlannedPresets { rows, saved })
    }

    /// Writes rows [`Engine::plan_prepared`] planned; the caller holds the edit lock since it
    /// planned them. Answers as [`Engine::set_prepared`] does.
    pub(super) async fn write_prepared(
        &self,
        slug: &WorkspaceSlug,
        rows: PresetRows,
    ) -> Result<(PresetList, Vec<PresetId>), EngineError> {
        self.write(slug, rows).await
    }

    /// The merged list of `slug` over the rows `saved` (as stored, or as a plan leaves them).
    pub(super) async fn prepared_over(
        &self,
        slug: &WorkspaceSlug,
        saved: &BTreeMap<PresetId, PresetChange>,
    ) -> Result<PresetList, EngineError> {
        self.merged(slug, saved).await
    }

    /// Drops the person's title, icon, prompt and setup of plugin presets `ids` (**Reset**),
    /// keeping whether each is hidden and its order; a place row (`place:<place>`) goes whole. An own preset is
    /// [`EngineError::Invalid`] (it has nothing to go back to: [`Engine::delete_prepared`]); an
    /// id with no change is no error. Answers the list.
    pub async fn reset_prepared(
        &self,
        slug: &WorkspaceSlug,
        ids: Vec<PresetId>,
    ) -> Result<PresetList, EngineError> {
        let _edit = self.edit_workspace(slug).await;
        self.workspace(slug).await?;
        check_count(ids.len())?;
        if let Some(own) = ids.iter().find(|id| id.own_number().is_some()) {
            return Err(EngineError::Invalid(format!(
                "{own} is a preset of your own: delete it instead"
            )));
        }
        let saved = self.upgrade_stored(slug).await?;
        let mut rows = PresetRows::default();
        for id in ids {
            let Some(change) = saved.get(&id) else {
                continue;
            };
            if id.place().is_some() {
                rows.remove.push(id);
                continue;
            }
            let left = change.clone().reset();
            if left.is_empty() {
                rows.remove.push(id);
            } else {
                rows.set.push((id, left));
            }
        }
        Ok(self.write(slug, rows).await?.0)
    }

    /// Removes what the person set for `ids`: an own preset goes; a plugin's preset loses
    /// every change of it, hidden and order included. An id with nothing set is no error.
    /// Answers the list.
    pub async fn delete_prepared(
        &self,
        slug: &WorkspaceSlug,
        ids: Vec<PresetId>,
    ) -> Result<PresetList, EngineError> {
        let _edit = self.edit_workspace(slug).await;
        let planned = self.plan_delete(slug, ids).await?;
        Ok(self.write(slug, planned.rows).await?.0)
    }

    /// The rows [`Engine::delete_prepared`] would remove for `ids`, with its checks, and the
    /// rows saved now; nothing is written. The caller holds the workspace's edit lock, as for
    /// [`Engine::plan_prepared`].
    pub(super) async fn plan_delete(
        &self,
        slug: &WorkspaceSlug,
        ids: Vec<PresetId>,
    ) -> Result<PlannedPresets, EngineError> {
        self.workspace(slug).await?;
        check_count(ids.len())?;
        let saved = self.upgrade_stored(slug).await?;
        let rows = PresetRows {
            remove: ids
                .into_iter()
                .filter(|id| saved.contains_key(id))
                .collect(),
            ..PresetRows::default()
        };
        Ok(PlannedPresets { rows, saved })
    }

    /// Writes `rows`, publishes each row that changed, and answers the list after and the ids
    /// given to the added presets.
    async fn write(
        &self,
        slug: &WorkspaceSlug,
        rows: PresetRows,
    ) -> Result<(PresetList, Vec<PresetId>), EngineError> {
        if rows == PresetRows::default() {
            let saved = self.ports.store.prepared_presets(slug).await?;
            return Ok((self.merged(slug, &saved).await?, Vec::new()));
        }
        let mut ops: Vec<PatchOp> = rows
            .set
            .iter()
            .map(|(id, change)| PatchOp::set(path!["prepared", id.as_str()], change))
            .collect();
        ops.extend(
            rows.remove
                .iter()
                .map(|id| PatchOp::set(path!["prepared", id.as_str()], &None::<PresetChange>)),
        );
        let fresh = rows.add.clone();
        let added = self.ports.store.change_prepared_presets(slug, rows).await?;
        ops.extend(
            added
                .iter()
                .zip(&fresh)
                .map(|(id, change)| PatchOp::set(path!["prepared", id.as_str()], change)),
        );
        self.ports
            .sink
            .publish(&Topic::Workspace(slug.clone()), ops);
        let saved = self.ports.store.prepared_presets(slug).await?;
        Ok((self.merged(slug, &saved).await?, added))
    }

    async fn merged(
        &self,
        slug: &WorkspaceSlug,
        saved: &BTreeMap<PresetId, PresetChange>,
    ) -> Result<PresetList, EngineError> {
        let options = self.choice_options_in(Some(slug)).await?;
        let plugins = self.ports.plugins.snapshot(slug);
        Ok(merge(&plugins, saved, &options))
    }
}

/// The person's change of plugin preset `entry` names no `env.*`: a plugin's preset stays one,
/// whoever wrote its prompt (wiki: Prepared conversations, Security). The person copies it into
/// their own to read a variable.
fn check_override_env(
    plugin: &str,
    entry: &MenuEntry,
    change: &PresetChange,
) -> Result<(), String> {
    let Some(prompt) = &change.prompt else {
        return Ok(());
    };
    let info = template_info(prompt, change.syntax)?;
    match info.env.first() {
        Some(name) => Err(env_refusal(&entry.id, plugin, name)),
        None => Ok(()),
    }
}

fn check_count(n: usize) -> Result<(), EngineError> {
    if n > MAX_CHANGE {
        return Err(EngineError::Invalid(format!(
            "{n} presets: at most {MAX_CHANGE} a call"
        )));
    }
    Ok(())
}

/// A batch of edits checked by [`Engine::plan_prepared`]: what it writes, over the rows saved
/// when it was planned.
pub(super) struct PlannedPresets {
    /// What [`Engine::write_prepared`] writes.
    pub(super) rows: PresetRows,
    /// The workspace's rows as saved when planned.
    pub(super) saved: BTreeMap<PresetId, PresetChange>,
}

/// The rows a batch of preset edits writes, built one edit at a time.
struct EditPlan<'a> {
    /// The workspace's rows as saved.
    saved: &'a BTreeMap<PresetId, PresetChange>,
    /// The presets the workspace's plugins ship, by id.
    shipped: &'a BTreeMap<PresetId, (&'a str, &'a MenuEntry)>,
    rows: PresetRows,
    /// The ids named so far: each at most once.
    named: BTreeSet<PresetId>,
}

impl EditPlan<'_> {
    /// Adds one edit's row: a new own preset, a place row, an own preset replaced, or the
    /// person's change of a shipped one (narrowed to what differs).
    fn take(&mut self, edit: PresetEdit) -> Result<(), String> {
        let Some(id) = edit.id else {
            check_own(&edit.preset)?;
            self.rows.add.push(edit.preset);
            return Ok(());
        };
        if !self.named.insert(id.clone()) {
            return Err(format!("{id} is named twice"));
        }
        if id.place().is_some() {
            check_place_row(&edit.preset)?;
            self.set_or_remove(id, edit.preset);
            return Ok(());
        }
        if id.own_number().is_some() {
            if !self.saved.contains_key(&id) {
                return Err(format!("no preset {id} in this workspace"));
            }
            check_own(&edit.preset)?;
            self.rows.set.push((id, edit.preset));
            return Ok(());
        }
        let shipped = self.shipped;
        let (plugin, entry) = shipped
            .get(&id)
            .ok_or_else(|| format!("no plugin added to this workspace ships the preset {id}"))?;
        check_override(&edit.preset)?;
        check_override_env(plugin, entry, &edit.preset)?;
        self.set_or_remove(id, narrow(edit.preset, entry));
        Ok(())
    }

    /// A change left with nothing removes its row.
    fn set_or_remove(&mut self, id: PresetId, change: PresetChange) {
        if change.is_empty() {
            self.rows.remove.push(id);
        } else {
            self.rows.set.push((id, change));
        }
    }
}
