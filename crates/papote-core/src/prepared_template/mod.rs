//! The template language of a prepared conversation (wiki: Prepared conversations, Template
//! language): MiniJinja, rendered by the core and never by the shell.
//!
//! [`check`] parses a template and says which `env`, `papote`, `fact` and `input` names it
//! spells out; [`render`] fills it from a [`RenderContext`]. The namespaces are the only names a
//! template may use; an undefined value is an error unless the template says `default`. The
//! reader of the process environment sits with the caller: it passes only the `env` names
//! [`check`] found, never the whole environment, and [`render`] drops any other it was given.
//!
//! A template written in the old `{fact}` syntax is converted by [`legacy::legacy_to_jinja`]
//! before it reaches this module ([`TemplateSyntax`] says which a template is).

mod keys;
pub mod legacy;
mod parts;
mod syntax;
mod unclosed;

pub use parts::{PartSource, RenderPart, Rendering};
pub use syntax::{TemplateSyntax, to_jinja};

use crate::plugin::prepared::MAX_PROMPT_CHARS;
use minijinja::syntax::SyntaxConfig;
use minijinja::{AutoEscape, Environment, Error, ErrorKind, UndefinedBehavior};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use ts_rs::TS;

/// The only top-level names a template may use.
pub const NAMESPACES: [&str; 4] = ["env", "papote", "fact", "input"];

/// What one render may spend, in MiniJinja's fuel (about one unit per instruction): enough for
/// any template of [`MAX_PROMPT_CHARS`] characters over real inputs, a stop for a runaway loop.
const FUEL: u64 = 200_000;

/// A template that does not check or does not render: the line it points at, when known, and a
/// plain message.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TemplateError {
    /// The line of the template, from 1, when the engine knows it.
    pub line: Option<usize>,
    /// What is wrong, in a sentence.
    pub message: String,
}

impl TemplateError {
    /// An error at `line` (from 1), when known.
    pub fn new(line: Option<usize>, message: impl Into<String>) -> Self {
        Self {
            line,
            message: message.into(),
        }
    }

    /// The engine's error in a sentence: a syntax error is the engine's detail alone (the
    /// person reads it in the editor, under "Template error"), any other its kind and detail.
    fn from_engine(e: &Error) -> Self {
        let message = match e.detail() {
            Some(detail) if e.kind() == ErrorKind::SyntaxError => sentence(detail),
            Some(detail) => format!("{}: {detail}", e.kind()),
            None => e.kind().to_string(),
        };
        Self::new(e.line(), message)
    }

    /// The error of `template`, which `engine` could not parse: a block left open is named, with
    /// the line it opens on and its end tag, when the template parses once that tag is added
    /// (wiki: mockup 3b); otherwise the engine's own words.
    fn of_parse(engine: &Environment<'_>, template: &str, e: &Error) -> Self {
        if e.kind() == ErrorKind::SyntaxError
            && let Some(open) = unclosed::unclosed(template)
            && engine
                .template_from_str(&format!("{template}{}", open.end))
                .is_ok()
        {
            let message = format!(
                "Unexpected end of template: the {} block opened on line {} is never closed. \
                 Add {}.",
                open.tag, open.line, open.end
            );
            return Self::new(Some(open.line), message);
        }
        Self::from_engine(e)
    }
}

/// `detail` as a sentence: a capital first letter and a full stop.
fn sentence(detail: &str) -> String {
    let mut chars = detail.chars();
    let Some(first) = chars.next() else {
        return String::new();
    };
    let mut text: String = first.to_uppercase().chain(chars).collect();
    if !text.ends_with(['.', '!', '?']) {
        text.push('.');
    }
    text
}

impl fmt::Display for TemplateError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.line {
            Some(line) => write!(f, "line {line}: {}", self.message),
            None => f.write_str(&self.message),
        }
    }
}

impl std::error::Error for TemplateError {}

/// What an input variable holds, as `input.<name>` gives it to a template.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum InputValue {
    /// A text, multi-line or choice input.
    Text(String),
    /// A yes/no input.
    Flag(bool),
    /// A list input: one string per item.
    List(Vec<String>),
}

/// The four namespaces a render reads. A name left out is undefined, so an error unless the
/// template uses `default`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RenderContext {
    /// Process environment variables: only the names [`TemplateInfo::env`] listed.
    pub env: BTreeMap<String, String>,
    /// Env names with no value, rendered as an empty text marked missing (a part with
    /// `missing`), for the preview of a start that cannot go: never what a start sends. A
    /// name also in `env` takes its value.
    pub missing_env: BTreeSet<String>,
    /// What Papote knows anywhere (`papote.branch`…).
    pub papote: BTreeMap<String, String>,
    /// The facts of the place the template is started from.
    pub fact: BTreeMap<String, String>,
    /// The values of the declared inputs.
    pub input: BTreeMap<String, InputValue>,
}

/// The names a template spells out, per namespace (`env.NAME` gives `NAME`).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TemplateInfo {
    /// The `env.NAME` names: the only ones the caller may read from the environment.
    pub env: BTreeSet<String>,
    /// The `papote.NAME` names.
    pub papote: BTreeSet<String>,
    /// The `fact.NAME` names, and the constant keys of `fact["a-b"]`.
    pub fact: BTreeSet<String>,
    /// The `input.NAME` names.
    pub input: BTreeSet<String>,
}

/// The names a template spells out, as the shell reads them: each list sorted. Empty lists
/// when the template does not check.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct TemplateUses {
    /// The `env.NAME` names: the machine's variables it reads (a person's own preset only).
    pub env: Vec<String>,
    /// The `papote.NAME` names.
    pub papote: Vec<String>,
    /// The `fact.NAME` names.
    pub fact: Vec<String>,
    /// The `input.NAME` names.
    pub input: Vec<String>,
}

impl From<&TemplateInfo> for TemplateUses {
    fn from(info: &TemplateInfo) -> Self {
        let list = |s: &BTreeSet<String>| s.iter().cloned().collect();
        Self {
            env: list(&info.env),
            papote: list(&info.papote),
            fact: list(&info.fact),
            input: list(&info.input),
        }
    }
}

fn engine() -> Result<Environment<'static>, TemplateError> {
    let mut env = Environment::new();
    env.set_undefined_behavior(UndefinedBehavior::Strict);
    env.set_auto_escape_callback(|_| AutoEscape::None);
    env.set_fuel(Some(FUEL));
    // In every build: an undefined value's error then names its expression (`env.X` is
    // undefined), so one cause is told from another. Only the kind and that detail are read
    // ([`TemplateError::from_engine`]), never the debug info with the values it attaches.
    env.set_debug(true);
    env.set_syntax(syntax_config()?);
    Ok(env)
}

/// Jinja's default whitespace (no `trim_blocks`, no `lstrip_blocks`), but a template's last
/// newline is kept: the text a person wrote is the text that is sent. The engine and the lexer
/// read a template the same way.
fn syntax_config() -> Result<SyntaxConfig, TemplateError> {
    SyntaxConfig::builder()
        .keep_trailing_newline(true)
        .build()
        .map_err(|e| TemplateError::from_engine(&e))
}

fn check_size(template: &str) -> Result<(), TemplateError> {
    let chars = template.chars().count();
    if chars > MAX_PROMPT_CHARS {
        return Err(TemplateError::new(
            None,
            format!("the template has {chars} characters; at most {MAX_PROMPT_CHARS}"),
        ));
    }
    Ok(())
}

/// The line (from 1) of the first place `word` is written in `template`, when it is.
fn line_of(template: &str, word: &str) -> Option<usize> {
    let at = template.find(word)?;
    Some(1 + template[..at].matches('\n').count())
}

/// Parses `template` and lists the names it spells out.
///
/// An error: the template is over [`MAX_PROMPT_CHARS`] characters, does not parse (the line and
/// the engine's message), looks up `env` dynamically (`env[input.x]`, `env | items`: only a name
/// written out is read from the machine), or uses a top-level name that is not one of
/// [`NAMESPACES`], a loop variable or a name the template sets (`range`, `namespace`… are not
/// offered).
pub fn check(template: &str) -> Result<TemplateInfo, TemplateError> {
    check_size(template)?;
    inspect(template)
}

/// [`check`] without the cap: for a template converted from legacy text, whose cap is its
/// author's text's, not the longer text the conversion makes.
fn inspect(template: &str) -> Result<TemplateInfo, TemplateError> {
    let engine = engine()?;
    let parsed = engine
        .template_from_str(template)
        .map_err(|e| TemplateError::of_parse(&engine, template, &e))?;
    let mut info = TemplateInfo::default();
    // Sorted, so the first fault reported does not depend on the hash order.
    let mut used: Vec<String> = parsed.undeclared_variables(true).into_iter().collect();
    used.sort();
    for path in &used {
        let (head, rest) = path.split_once('.').unwrap_or((path.as_str(), ""));
        let name = rest.split('.').next().unwrap_or_default();
        let set = match head {
            "env" if name.is_empty() => {
                return Err(TemplateError::new(
                    line_of(template, "env"),
                    "`env` is looked up by a computed name; write the variable out, as env.NAME",
                ));
            }
            "env" => &mut info.env,
            "papote" => &mut info.papote,
            "fact" => &mut info.fact,
            "input" => &mut info.input,
            other => {
                return Err(TemplateError::new(
                    line_of(template, other),
                    format!(
                        "`{other}` is not defined here: a template reads only {}",
                        NAMESPACES.join(", ")
                    ),
                ));
            }
        };
        if !name.is_empty() {
            set.insert(name.to_owned());
        }
    }
    // `NS["key"]`, which the engine's list leaves out; `env` is never read this way.
    let free: BTreeSet<&str> = used
        .iter()
        .map(|p| p.split('.').next().unwrap_or_default())
        .collect();
    for (ns, key) in keys::lookups(
        template,
        syntax_config()?,
        &["papote", "fact", "input"],
        &free,
    ) {
        let set = match ns.as_str() {
            "papote" => &mut info.papote,
            "fact" => &mut info.fact,
            _ => &mut info.input,
        };
        set.insert(key);
    }
    Ok(info)
}

/// Renders `template` from `ctx`, after the checks of [`check`].
///
/// An error: any of [`check`]'s, a value the template reads that `ctx` lacks and that has no
/// `default`, or a template that runs out of fuel. Only the `env` names the template spells out
/// are exposed, whatever `ctx.env` holds.
pub fn render(template: &str, ctx: &RenderContext) -> Result<String, TemplateError> {
    check_size(template)?;
    render_inner(template, ctx).map(|r| r.text)
}

fn render_inner(template: &str, ctx: &RenderContext) -> Result<Rendering, TemplateError> {
    let info = inspect(template)?;
    let mut ctx = ctx.clone();
    ctx.env.retain(|name, _| info.env.contains(name));
    ctx.missing_env
        .retain(|name| info.env.contains(name) && !ctx.env.contains_key(name));
    parts::render_parts(engine()?, template, &ctx)
}

/// [`check`] for a template stored with its `syntax` marker: a legacy one is converted first.
/// The cap counts the stored text.
pub fn check_as(prompt: &str, syntax: TemplateSyntax) -> Result<TemplateInfo, TemplateError> {
    check_size(prompt)?;
    inspect(&to_jinja(prompt, syntax))
}

/// [`render`] for a template stored with its `syntax` marker: a legacy one is converted first.
pub fn render_as(
    prompt: &str,
    syntax: TemplateSyntax,
    ctx: &RenderContext,
) -> Result<String, TemplateError> {
    render_parts_as(prompt, syntax, ctx).map(|r| r.text)
}

/// [`render_as`] with the parts of the text: which runs came from which value (see
/// [`Rendering`]). The text is the one [`render_as`] gives: the parts never change it.
pub fn render_parts_as(
    prompt: &str,
    syntax: TemplateSyntax,
    ctx: &RenderContext,
) -> Result<Rendering, TemplateError> {
    check_size(prompt)?;
    render_inner(&to_jinja(prompt, syntax), ctx)
}

#[cfg(test)]
mod bounds_tests;
#[cfg(test)]
mod legacy_tests;
#[cfg(test)]
mod lookup_tests;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod unclosed_tests;
