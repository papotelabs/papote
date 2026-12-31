//! The editor's live check of a preset (wiki: Prepared conversations, 3b. Editor: template
//! error): the template renders with sample values, inputs at their defaults and every other
//! value a placeholder. Reads nothing from the machine.

use super::checked_info;
use crate::plugin::prepared::{ALWAYS_FACTS, check_setup};
use crate::prepared_template::{RenderContext, TemplateError, TemplateInfo, render_as};
use crate::presets::inputs::{check_inputs, resolve_all};
use crate::presets::merge::PreparedPreset;
use std::collections::{BTreeMap, BTreeSet};

/// The placeholder of each of `names` in namespace `ns`: its own path (`fact.message`).
fn samples(ns: &str, names: &BTreeSet<String>) -> BTreeMap<String, String> {
    names
        .iter()
        .map(|n| (n.clone(), format!("{ns}.{n}")))
        .collect()
}

/// Checks `preset` as Save and Test start need it: a prompt that is not blank and checks, no
/// `env.*` in a plugin's preset, inputs well declared and the only ones named, a setup with no
/// approval level, and a render with sample values that succeeds. Answers the names the
/// template uses; an error carries its line when known.
pub fn check_preset(preset: &PreparedPreset) -> Result<TemplateInfo, TemplateError> {
    if preset.prompt.trim().is_empty() {
        return Err(TemplateError::new(None, "the prompt is empty"));
    }
    check_inputs(&preset.inputs).map_err(|e| TemplateError::new(None, format!("inputs: {e}")))?;
    let info = checked_info(preset)?;
    if let Some(choice) = &preset.choice {
        check_setup("", choice).map_err(|e| TemplateError::new(None, e))?;
    }
    // Inputs at their defaults, else empty: a `file` input's path is `""` and a `conversation`
    // input (which takes no default) is `""`, so no title is looked up and nothing is read.
    let (input, _) = resolve_all(&preset.inputs, &BTreeMap::new(), &BTreeMap::new())
        .map_err(|e| TemplateError::new(None, e))?;
    // `uses` keeps the facts of a legacy prompt shown converted (`fact["tree-row"]`), which
    // MiniJinja does not list.
    let facts: BTreeSet<String> = info.fact.iter().chain(&preset.uses.fact).cloned().collect();
    let mut fact = samples("fact", &facts);
    for name in ALWAYS_FACTS {
        fact.entry(name.to_owned())
            .or_insert_with(|| format!("fact.{name}"));
    }
    let ctx = RenderContext {
        env: samples("env", &info.env),
        papote: samples("papote", &info.papote),
        fact,
        input,
        ..RenderContext::default()
    };
    render_as(&preset.prompt, preset.syntax, &ctx)?;
    Ok(info)
}
