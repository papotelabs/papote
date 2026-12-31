//! A preset as the editor has it before it is saved (wiki: Prepared conversations, 3. Prepared
//! conversation editor): what Test start renders and the live check checks. Nothing is written.

use super::{Engine, EngineError};
use crate::conversation::Workspace;
use crate::ids::WorkspaceSlug;
use crate::presets::merge::{PreparedPreset, draft_preset, plugin_presets};
use crate::presets::{PresetChange, PresetId, next_own};

impl Engine {
    /// `draft` as a preset of workspace `slug`, with the workspace: a change of the plugin
    /// preset `id` names, else (an `own.<n>` id, or none: a new one) a preset of the person's
    /// own. [`EngineError::Invalid`] for a place row's id or a plugin preset no plugin of the
    /// workspace ships. Not checked here: the caller renders or checks it.
    pub async fn prepared_draft(
        &self,
        slug: &WorkspaceSlug,
        id: Option<&PresetId>,
        draft: &PresetChange,
    ) -> Result<(PreparedPreset, Workspace), EngineError> {
        let workspace = self.workspace(slug).await?;
        let saved = self.saved_presets(slug).await?;
        let options = self.choice_options_in(Some(slug)).await?;
        let plugins = self.ports.plugins.snapshot(slug);
        let shipped = plugin_presets(&plugins);
        let preset = match id {
            None => draft_preset(PresetId::own(next_own(saved.keys())), None, draft, &options),
            Some(id) if id.place().is_some() => {
                return Err(EngineError::Invalid(format!(
                    "{id} is a place, not a preset"
                )));
            }
            Some(id) if id.own_number().is_some() => {
                draft_preset(id.clone(), None, draft, &options)
            }
            Some(id) => {
                let entry = shipped.get(id).ok_or_else(|| {
                    EngineError::Invalid(format!(
                        "no plugin added to this workspace ships the preset {id}"
                    ))
                })?;
                draft_preset(id.clone(), Some(*entry), draft, &options)
            }
        };
        Ok((preset, workspace))
    }
}
