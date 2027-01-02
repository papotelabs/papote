//! Rendering one prepared conversation for a start (wiki: Prepared conversations, Sending): the
//! preset's template filled from the place's facts, the values of its inputs, what Papote knows
//! (`papote.*`) and the environment names it spells out. Pure: the caller reads the machine
//! (environment, Git, clock) through the two closures, which are asked only for the names the
//! template uses, so no other value is ever read.
//!
//! The text comes with its parts ([`RenderPart`]): joined, they are the text. An env name the
//! machine lacks and the template reads without `default` fails the render, which then says
//! every such name and, when nothing else is wrong, the preview with each shown missing.

mod check;
mod missing;

pub use check::check_preset;

use crate::plugin::prepared::{env_refusal, template_check};
use crate::prepared_template::{RenderContext, RenderPart, TemplateError, TemplateInfo};
use crate::presets::OWN;
use crate::presets::inputs::{ConversationTitles, check_declared, resolve_all};
use crate::presets::merge::PreparedPreset;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeMap;
use ts_rs::TS;

/// Most characters of one fact, `papote.selection`, `papote.file` or one-off env value.
pub const MAX_RUN_TEXT_CHARS: usize = 100_000;

/// Most facts and one-off env values one request carries.
pub const MAX_RUN_NAMES: usize = 50;

/// The shortest env value taken out of an error message: a shorter one would blot out the
/// message's own words, and says little of a secret.
const SCRUBBED_MIN_CHARS: usize = 3;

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
    /// The titles of the conversations the `conversation` inputs name, read by the caller from
    /// its store ([`crate::presets::inputs::conversation_refs`] says which): only those of the
    /// request's workspace that exist and are not deleted. One missing is refused.
    pub titles: ConversationTitles,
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
    /// The runs of `text` by source; joined, they are `text`.
    pub parts: Vec<RenderPart>,
    /// The env names the template used, with whether each is set. Never their values.
    pub env: Vec<EnvUse>,
    /// The `papote.*` values the template used (only the ones that have one).
    pub papote: BTreeMap<String, String>,
    /// The names of the inputs the template used.
    pub inputs: Vec<String>,
    /// The required inputs still empty, rendered empty: a start refuses them.
    pub missing_inputs: Vec<String>,
}

/// A template that does not check or does not render.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RenderFailure {
    /// Its line and message; never an env value.
    pub error: TemplateError,
    /// Every env name with no value that the template reads without `default`.
    pub missing_env: Vec<String>,
    /// The required inputs still empty.
    pub missing_inputs: Vec<String>,
    /// When only env values are missing: the preview, each missing one an empty part marked
    /// `missing`. Empty otherwise.
    pub parts: Vec<RenderPart>,
}

impl RenderFailure {
    fn of(error: TemplateError) -> Self {
        Self {
            error,
            missing_env: Vec::new(),
            missing_inputs: Vec::new(),
            parts: Vec::new(),
        }
    }
}

/// Why a render failed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RunError {
    /// The request is wrong (a place the preset is not offered at, an input value of the wrong
    /// kind, a text too long).
    Invalid(String),
    /// The template does not check or does not render: its line and message, and what is
    /// missing. A missing env value is one, naming the variable.
    Template(Box<RenderFailure>),
}

impl RunError {
    fn template(error: TemplateError) -> Self {
        Self::Template(Box::new(RenderFailure::of(error)))
    }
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

/// The line (from 1) of the first place `word` is written in `template`, when it is.
fn line_of(template: &str, word: &str) -> Option<usize> {
    let at = template.find(word)?;
    Some(1 + template[..at].matches('\n').count())
}

/// The template's names once it checks, refused when a plugin's preset names `env.*` (only the
/// person's own may read the machine) or the template names an undeclared input.
pub(crate) fn checked_info(preset: &PreparedPreset) -> Result<TemplateInfo, TemplateError> {
    // The engine's words alone: the person reads them under "Template error" in the editor.
    let info = template_check(&preset.prompt, preset.syntax)?;
    if preset.plugin != OWN
        && let Some(name) = info.env.first()
    {
        let entry = preset
            .id
            .as_str()
            .strip_prefix(&format!("{}.", preset.plugin))
            .unwrap_or(preset.id.as_str());
        return Err(TemplateError::new(
            line_of(&preset.prompt, &format!("env.{name}")),
            env_refusal(entry, &preset.plugin, name),
        ));
    }
    check_declared(&info, &preset.inputs).map_err(|m| {
        let name = m
            .split_whitespace()
            .find(|w| w.starts_with("input."))
            .map(|w| w.trim_end_matches(|c: char| !c.is_ascii_alphanumeric() && c != '_'));
        TemplateError::new(name.and_then(|n| line_of(&preset.prompt, n)), m)
    })?;
    Ok(info)
}

/// Renders `preset` for `req`. `papote_of` gives a `papote.<name>` value (`workspace`,
/// `folder`, `branch`, `date`, `time`; `selection` and `file` come from the request) and
/// `env_of` an environment variable's value; each is asked only for names the template
/// spells out, and a name it answers `None` for is undefined (an error unless the template says
/// `default`), except an env name with a one-off value in the request. A plugin's preset that
/// names `env.*` fails before any is read.
///
/// An error: [`RunError::Invalid`] for a bad request or input value; [`RunError::Template`]
/// for a template that does not check, names an undeclared input, reads an undefined value, or
/// an env name neither the machine nor the request has and that it reads without `default`.
/// A required input left empty is no error: it renders empty and is named in
/// `missing_inputs`. No error message holds an env value.
pub fn render_preset(
    preset: &PreparedPreset,
    req: &RunRequest,
    papote_of: impl Fn(&str) -> Option<String>,
    env_of: impl Fn(&str) -> Option<String>,
) -> Result<Rendered, RunError> {
    check_request(preset, req)?;
    let info = checked_info(preset).map_err(RunError::template)?;
    let (inputs, missing_inputs) =
        resolve_all(&preset.inputs, &req.inputs, &req.titles).map_err(RunError::Invalid)?;

    let mut ctx = RenderContext {
        input: inputs,
        fact: req.facts.clone(),
        ..RenderContext::default()
    };
    ctx.fact
        .entry("plugin".into())
        .or_insert_with(|| preset.plugin.clone());
    let mut env = Vec::new();
    let mut unset = Vec::new();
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
            None => unset.push(name.clone()),
        }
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
    match missing::render_with_unset(preset, &ctx, &unset) {
        Ok(r) => Ok(Rendered {
            text: r.text,
            parts: r.parts,
            env,
            papote: ctx.papote,
            inputs: info.input.into_iter().collect(),
            missing_inputs,
        }),
        Err(mut failure) => {
            failure.error.message = scrubbed(&failure.error.message, &ctx.env);
            failure.missing_inputs = missing_inputs;
            Err(RunError::Template(failure))
        }
    }
}

/// `message` with each env value of `env` (of [`SCRUBBED_MIN_CHARS`] or more) replaced by its
/// name: an engine's message may quote the value it choked on.
fn scrubbed(message: &str, env: &BTreeMap<String, String>) -> String {
    let mut out = message.to_owned();
    for (name, value) in env {
        if value.chars().count() >= SCRUBBED_MIN_CHARS {
            out = out.replace(value.as_str(), &format!("env.{name}"));
        }
    }
    out
}

#[cfg(test)]
mod env_tests;
#[cfg(test)]
mod tests;
