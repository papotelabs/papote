//! Which unset env names a template cannot do without (wiki: Prepared conversations, 2b. Start
//! dialog: missing env variable). An unset name is undefined, so an error, unless the template
//! reads it through `default` (or tests it with `is defined`): only the render can tell.
//!
//! The names are found by rendering: first with every unset name bound to an empty value marked
//! missing (the outcome to keep), then leaving each out in turn: a name whose absence keeps that
//! outcome is read through `default` and is not missing; one whose absence changes it is. At most
//! one render more than there are unset names, each bounded by the engine's fuel.

use super::{RenderFailure, line_of};
use crate::prepared_template::{RenderContext, Rendering, TemplateError, render_parts_as};
use crate::presets::merge::PreparedPreset;
use std::collections::BTreeSet;

/// Two outcomes are the same when both render, or both fail with the same error.
fn same(a: &Result<Rendering, TemplateError>, b: &Result<Rendering, TemplateError>) -> bool {
    match (a, b) {
        (Ok(_), Ok(_)) => true,
        (Err(x), Err(y)) => x == y,
        _ => false,
    }
}

/// Renders `preset` from `ctx`, whose `env` lacks the names `unset`. Every unset name the
/// template cannot do without is a failure naming them all, with the preview when nothing else
/// fails; a template that renders without them renders, as any other.
pub(super) fn render_with_unset(
    preset: &PreparedPreset,
    ctx: &RenderContext,
    unset: &[String],
) -> Result<Rendering, Box<RenderFailure>> {
    let render = |bound: &BTreeSet<String>| {
        let mut ctx = ctx.clone();
        ctx.missing_env.clone_from(bound);
        render_parts_as(&preset.prompt, preset.syntax, &ctx)
    };
    let mut bound: BTreeSet<String> = unset.iter().cloned().collect();
    let target = render(&bound);
    let mut last = target.clone();
    for name in unset {
        bound.remove(name);
        let got = render(&bound);
        if same(&got, &target) {
            last = got;
        } else {
            bound.insert(name.clone());
        }
    }
    if bound.is_empty() {
        return last.map_err(|e| Box::new(RenderFailure::of(e)));
    }
    let missing: Vec<String> = bound.into_iter().collect();
    let error = match &last {
        Ok(_) => not_set(&preset.prompt, &missing),
        Err(e) => e.clone(),
    };
    Err(Box::new(RenderFailure {
        error,
        parts: last.map(|r| r.parts).unwrap_or_default(),
        missing_env: missing,
        missing_inputs: Vec::new(),
    }))
}

/// The error of env names `missing` (sorted, one or more) the machine lacks: at the line of the
/// first, naming every one, never a value.
fn not_set(prompt: &str, missing: &[String]) -> TemplateError {
    let names: Vec<String> = missing.iter().map(|n| format!("env.{n}")).collect();
    let line = names.iter().filter_map(|n| line_of(prompt, n)).min();
    let message = match names.as_slice() {
        [one] => {
            format!("{one} is not set on this machine: set it, or give a value for this start")
        }
        many => format!(
            "{} are not set on this machine: set them, or give values for this start",
            many.join(", ")
        ),
    };
    TemplateError::new(line, message)
}
