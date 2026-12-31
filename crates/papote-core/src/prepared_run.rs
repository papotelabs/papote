//! Rendering one prepared conversation for a start (wiki: Prepared conversations, Sending): the
//! preset's template filled from the place's facts, the values of its inputs, what Papote knows
//! (`papote.*`) and the environment names it spells out. Pure: the caller reads the machine
//! (environment, Git, clock) through the two closures, which are asked only for the names the
//! template uses, so no other value is ever read.

use crate::plugin::prepared::template_info;
use crate::prepared_template::{RenderContext, TemplateError, render_as};
use crate::presets::inputs::{check_declared, resolve};
use crate::presets::merge::PreparedPreset;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeMap;
use ts_rs::TS;

/// Most characters of one fact, `papote.selection`, `papote.file` or one-off env value.
pub const MAX_RUN_TEXT_CHARS: usize = 100_000;

/// Most facts and one-off env values one request carries.
pub const MAX_RUN_NAMES: usize = 50;

/// What a start gives besides the preset.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct RunRequest {
    /// The place it is started from: one of the preset's.
    pub place: String,
    /// The facts the place gives. `plugin` is filled when left out; the caller gives
    /// `workspace` (its slug).
    pub facts: BTreeMap<String, String>,
    /// The values of the inputs, by name, as JSON (see [`crate::presets::inputs::resolve`]).
    pub inputs: BTreeMap<String, Value>,
    /// `papote.selection`: the text selected when started.
    pub selection: Option<String>,
    /// `papote.file`: the file open in the focused tab, relative to the workspace folder.
    pub file: Option<String>,
    /// One-off values for env names the machine lacks; never stored.
    pub env: BTreeMap<String, String>,
}

/// An environment name a template uses.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct EnvUse {
    /// The variable's name.
    pub name: String,
    /// Whether the machine's environment has it (a one-off value does not count).
    pub set: bool,
}

/// What a render made.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Rendered {
    /// The text a start sends.
    pub text: String,
    /// The env names the template used, with whether each is set. Never their values.
    pub env: Vec<EnvUse>,
    /// The `papote.*` values the template used (only the ones that have one).
    pub papote: BTreeMap<String, String>,
    /// The names of the inputs the template used.
    pub inputs: Vec<String>,
}

/// Why a render failed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RunError {
    /// The request is wrong (a place the preset is not offered at, an input value of the wrong
    /// kind, a required input empty, a text too long).
    Invalid(String),
    /// The template does not check or does not render: its line and message.
    Template(TemplateError),
    /// Env names the template reads that neither the machine nor the request has.
    MissingEnv {
        /// The names, in the template's order of use.
        missing: Vec<String>,
        /// Every env name the template uses, with whether the machine has it.
        env: Vec<EnvUse>,
        /// The message naming them.
        error: TemplateError,
    },
}

fn too_long(what: &str, text: &str) -> Result<(), RunError> {
    if text.chars().count() > MAX_RUN_TEXT_CHARS {
        return Err(RunError::Invalid(format!(
            "{what} has more than {MAX_RUN_TEXT_CHARS} characters"
        )));
    }
    Ok(())
}

fn check_request(preset: &PreparedPreset, req: &RunRequest) -> Result<(), RunError> {
    if !preset.places.contains(&req.place) {
        return Err(RunError::Invalid(format!(
            "the preset {} is not offered at the place {:?}",
            preset.id, req.place
        )));
    }
    if req.facts.len() > MAX_RUN_NAMES || req.env.len() > MAX_RUN_NAMES {
        return Err(RunError::Invalid(format!(
            "at most {MAX_RUN_NAMES} facts and {MAX_RUN_NAMES} env values a start"
        )));
    }
    for (name, v) in req.facts.iter().chain(&req.env) {
        too_long(&format!("the value of {name:?}"), v)?;
    }
    too_long("`selection`", req.selection.as_deref().unwrap_or_default())?;
    too_long("`file`", req.file.as_deref().unwrap_or_default())
}

/// Renders `preset` for `req`. `papote_of` gives a `papote.<name>` value (`workspace`,
/// `folder`, `branch`, `date`, `time`; `selection` and `file` come from the request) and
/// `env_of` an environment variable's value; each is asked only for names the template
/// spells out, and a name it answers `None` for is undefined (an error unless the template says
/// `default`), except an env name with a one-off value in the request.
///
/// An error: [`RunError::Invalid`] for a bad request or input value; [`RunError::Template`]
/// for a template that does not check, names an undeclared input or reads an undefined value;
/// [`RunError::MissingEnv`] for env names neither the machine nor the request has.
pub fn render_preset(
    preset: &PreparedPreset,
    req: &RunRequest,
    papote_of: impl Fn(&str) -> Option<String>,
    env_of: impl Fn(&str) -> Option<String>,
) -> Result<Rendered, RunError> {
    check_request(preset, req)?;
    let tmpl = |message: String| RunError::Template(TemplateError::new(None, message));
    let info = template_info(&preset.prompt, preset.syntax)
        .map_err(|e| tmpl(format!("the template does not check: {e}")))?;
    check_declared(&info, &preset.inputs).map_err(tmpl)?;
    let inputs = resolve(&preset.inputs, &req.inputs).map_err(RunError::Invalid)?;

    let mut ctx = RenderContext {
        input: inputs,
        fact: req.facts.clone(),
        ..RenderContext::default()
    };
    ctx.fact
        .entry("plugin".into())
        .or_insert_with(|| preset.plugin.clone());
    let mut env = Vec::new();
    let mut missing = Vec::new();
    for name in &info.env {
        let machine = env_of(name);
        env.push(EnvUse {
            name: name.clone(),
            set: machine.is_some(),
        });
        match machine.or_else(|| req.env.get(name).cloned()) {
            Some(value) => {
                ctx.env.insert(name.clone(), value);
            }
            None => missing.push(name.clone()),
        }
    }
    if !missing.is_empty() {
        let list = missing
            .iter()
            .map(|n| format!("env.{n}"))
            .collect::<Vec<_>>()
            .join(", ");
        let verb = if missing.len() == 1 { "is" } else { "are" };
        return Err(RunError::MissingEnv {
            missing,
            env,
            error: TemplateError::new(
                None,
                format!(
                    "{list} {verb} not set on this machine: set it, or give a value for this \
                     start"
                ),
            ),
        });
    }
    for name in &info.papote {
        let value = match name.as_str() {
            "selection" => req.selection.clone(),
            "file" => req.file.clone(),
            other => papote_of(other),
        };
        if let Some(value) = value {
            ctx.papote.insert(name.clone(), value);
        }
    }
    let text = render_as(&preset.prompt, preset.syntax, &ctx).map_err(RunError::Template)?;
    Ok(Rendered {
        text,
        env,
        papote: ctx.papote,
        inputs: info.input.into_iter().collect(),
    })
}

mod draft;
pub use draft::PreparedDraft;

#[cfg(test)]
mod tests;
