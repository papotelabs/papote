//! A template that is not saved yet, as the preset editor checks and previews it: the same
//! rules as a person's own preset (MiniJinja, declared inputs, `env.*` allowed, an undefined
//! value an error), rendered by [`super::render_preset`] and never stored.

use crate::plugin::prepared::check_preset_place;
use crate::prepared_template::TemplateSyntax;
use crate::presets::inputs::{PresetInput, check_inputs};
use crate::presets::merge::PreparedPreset;
use crate::presets::{MAX_PLACES, PresetId};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

/// The parts of a preset the editor sends to render before saving.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[ts(export)]
pub struct PreparedDraft {
    /// The template, in MiniJinja.
    pub prompt: String,
    /// The inputs it declares.
    #[serde(default)]
    #[ts(optional, as = "Option<Vec<PresetInput>>")]
    pub inputs: Vec<PresetInput>,
    /// Where it is offered: one to a few valid places.
    pub places: Vec<String>,
}

impl PreparedDraft {
    /// The preset this draft stands for, to render and never to store. The template itself is
    /// not checked here: the render reports it as a failed result with its line.
    ///
    /// # Errors
    ///
    /// A sentence when `places` is empty, too long, names a place twice or an invalid one, or
    /// `inputs` does not check.
    pub fn into_preset(self) -> Result<PreparedPreset, String> {
        if self.places.is_empty() || self.places.len() > MAX_PLACES {
            return Err(format!("a draft needs 1 to {MAX_PLACES} `places`"));
        }
        for (i, place) in self.places.iter().enumerate() {
            if self.places[..i].contains(place) {
                return Err(format!("`places` names {place:?} twice"));
            }
            check_preset_place(place)?;
        }
        check_inputs(&self.inputs).map_err(|e| format!("`inputs`: {e}"))?;
        Ok(PreparedPreset {
            id: PresetId::own(0),
            plugin: "own".into(),
            place: self.places[0].clone(),
            places: self.places,
            title: "Draft".into(),
            icon: None,
            prompt: self.prompt,
            syntax: TemplateSyntax::Jinja,
            inputs: self.inputs,
            needs_dialog: false,
            needs: Vec::new(),
            choice: None,
            group: None,
            priority: 0,
            when: None,
            hidden: false,
            order: None,
            edited: false,
            missing: Vec::new(),
        })
    }
}
