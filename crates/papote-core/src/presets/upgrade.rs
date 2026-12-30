//! The one-time rewrite of the person's stored presets (wiki: Prepared conversations,
//! Migration): a legacy `{fact}` template is converted to MiniJinja and marked `syntax: "jinja"`,
//! and the single `place` becomes `places`. Idempotent: a row already in the new form is left
//! as it is, so running it at every start, or twice, writes nothing the second time.

use super::{PresetChange, PresetId};
use crate::plugin::prepared::{MAX_PROMPT_CHARS, template_info};
use crate::prepared_template::{TemplateSyntax, to_jinja};
use std::collections::BTreeMap;

impl PresetChange {
    /// This change in the form the current readers store: `place` as a list of one in `places`,
    /// and a legacy prompt converted. A prompt whose conversion would pass the length cap stays
    /// legacy (it still renders, converted on the fly).
    #[must_use]
    pub fn upgraded(mut self) -> Self {
        if let Some(place) = self.place.take() {
            self.places.get_or_insert_with(|| vec![place]);
        }
        if self.syntax.is_legacy()
            && let Some(prompt) = &self.prompt
        {
            let converted = to_jinja(prompt, TemplateSyntax::Legacy);
            // A template that does not read as legacy (it was refused when saved) is left be.
            let reads = template_info(prompt, TemplateSyntax::Legacy).is_ok();
            if reads && converted.chars().count() <= MAX_PROMPT_CHARS {
                self.prompt = Some(converted.into_owned());
                self.syntax = TemplateSyntax::Jinja;
            }
        }
        self
    }
}

/// The rows of `saved` the rewrite changes, each with its upgraded form; none when every row is
/// already in the new form. Place rows (`place:<place>`) hold no template and are left alone.
pub fn rows_to_upgrade(saved: &BTreeMap<PresetId, PresetChange>) -> Vec<(PresetId, PresetChange)> {
    saved
        .iter()
        .filter(|(id, _)| id.place().is_none())
        .filter_map(|(id, change)| {
            let up = change.clone().upgraded();
            (up != *change).then(|| (id.clone(), up))
        })
        .collect()
}

#[cfg(test)]
mod tests;
