//! A prepared conversation: the `prepared` alternative of a `shell.menu` entry (wiki: Prepared
//! conversations, The contribution and Placeholders).
//!
//! The reader checks what it can know when the manifest is read: the template's shape (its
//! `{placeholders}`, `{{` and `}}` for literal braces, the 10,000-character cap), the setup
//! (`agent`, `provider`, `model`, `effort` only), and, for a place whose facts it knows (a
//! core place, or a menu this plugin offers itself), that every placeholder names one of
//! them. The expansion itself is the shell's, at click time: only it has the facts.

use super::contribute::Contributions;
use super::names::{PluginId, check_entry_id};
use super::offer::{OfferEntry, SlotKind};
use super::slots::MenuEntry;
use crate::choice::ChoicePatch;
use crate::prepared_template::{TemplateError, TemplateInfo, TemplateSyntax, check_as};
use crate::presets::inputs::{PresetInput, check_declared, check_inputs};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use ts_rs::TS;

/// The place of the New-conversation form's wand, offered by the shell; its only facts are
/// the ones every place has.
pub const START_PLACE: &str = "start";

/// The place of the conversation list's New menu (the split part of **+ New**), offered by the
/// shell; its only facts are the ones every place has. It takes presets only.
pub const NEW_MENU_PLACE: &str = "new-menu";

/// The place of a conversation's own menu (a right-click on its row, its `⋯` menu, the open
/// conversation's header), offered by the shell and left out when several conversations are
/// selected. Its facts are [`CONVERSATION_ITEM_FACTS`]. It takes `handler`, `command` and
/// `copy` items only: the shell draws no submenu and no preset there, so neither a manifest
/// nor a person's preset may name it for one.
pub const CONVERSATION_ITEM_PLACE: &str = "conversation/item";

/// The facts of [`CONVERSATION_ITEM_PLACE`], as the shell gives them in `context`:
/// `conversation` (its id), `title`, `workPlace` (`own`: a folder of its own; `shared`: a
/// folder made for another conversation; `own-pending`: its own folder, not made yet;
/// `workspace`: the workspace folder) and `folder` (the working folder's path relative to the
/// workspace folder, given only for `own` and `shared`).
pub const CONVERSATION_ITEM_FACTS: [&str; 4] = ["conversation", "title", "workPlace", "folder"];

/// The longest template, in characters (a fixed limit, not a setting).
pub const MAX_PROMPT_CHARS: usize = 10_000;

/// Facts every place has: the workspace's slug and the id of the plugin that shipped it.
pub const ALWAYS_FACTS: [&str; 2] = ["workspace", "plugin"];

/// `prepared` of a `shell.menu` entry: picking the item opens a new conversation with this
/// setup and the template, expanded from the place's facts, in its composer, never sent.
///
/// Invariants once read: `prompt` is not blank, at most [`MAX_PROMPT_CHARS`] characters, and
/// its braces are well formed; `choice` sets no `approvalMode`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[ts(export)]
pub struct PreparedConversation {
    /// The template: Markdown with `{fact}` placeholders (`{{` and `}}` write a brace), or
    /// MiniJinja when `syntax` says `"jinja"`.
    pub prompt: String,
    /// Which language `prompt` is in; absent: the `{fact}` one, converted on read.
    #[serde(default, skip_serializing_if = "TemplateSyntax::is_legacy")]
    #[ts(optional, as = "Option<TemplateSyntax>")]
    pub syntax: TemplateSyntax,
    /// The setup the conversation is created with (`conversation.create`'s `choice`); an
    /// absent field takes the workspace's default, as does one the workspace lacks.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub choice: Option<ChoicePatch>,
    /// The inputs the person fills in a Start dialog, each `input.<name>` in the template.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[ts(optional, as = "Option<Vec<PresetInput>>")]
    pub inputs: Vec<PresetInput>,
}

/// The placeholders of `prompt`, in order, repeats kept; an error names a malformed brace or
/// name.
pub fn placeholders(prompt: &str) -> Result<Vec<&str>, String> {
    let mut out = Vec::new();
    let mut rest = prompt;
    while let Some(i) = rest.find(['{', '}']) {
        let (brace, after) = (&rest[i..=i], &rest[i + 1..]);
        if let Some(escaped) = after.strip_prefix(brace) {
            rest = escaped;
            continue;
        }
        if brace == "}" {
            return Err("a lone `}`; write `}}` for a literal brace".into());
        }
        let end = after
            .find(['{', '}'])
            .filter(|&e| after[e..].starts_with('}'))
            .ok_or("a `{` is not closed; write `{{` for a literal brace")?;
        let name = &after[..end];
        check_entry_id(name).map_err(|_| {
            format!(
                "placeholder {{{name}}} must name a fact (lowercase letters, digits, '-', '_'); \
                 write `{{{{` for a literal brace"
            )
        })?;
        out.push(name);
        rest = &after[end + 1..];
    }
    Ok(out)
}

/// Checks the entry's `prepared` alone, and that it carries nothing a preset cannot have
/// (`keys`, `danger`); `Ok` when the entry is not prepared.
pub(super) fn check_prepared(m: &MenuEntry) -> Result<(), String> {
    let Some(p) = &m.prepared else {
        return Ok(());
    };
    if m.keys.is_some() {
        return Err("a `prepared` item has no `keys`".into());
    }
    if m.danger {
        return Err("a `prepared` item is never `danger`".into());
    }
    check_template("prepared.", &p.prompt, p.syntax, p.choice.as_ref())?;
    check_inputs_used("prepared.", &p.prompt, p.syntax, &p.inputs)
}

/// Checks a preset's declared inputs, and that its template names only declared ones.
pub fn check_inputs_used(
    prefix: &str,
    prompt: &str,
    syntax: TemplateSyntax,
    inputs: &[PresetInput],
) -> Result<(), String> {
    check_inputs(inputs).map_err(|e| format!("`{prefix}inputs`: {e}"))?;
    let info = template_info(prompt, syntax).map_err(|e| format!("`{prefix}prompt`: {e}"))?;
    check_declared(&info, inputs).map_err(|e| format!("`{prefix}prompt`: {e}"))
}

/// Checks a preset's template and setup, a plugin's or the person's (wiki: Prepared
/// conversations, The person's presets): the prompt is not blank, has at most
/// [`MAX_PROMPT_CHARS`] characters and is a template that checks (well-formed braces in the
/// legacy syntax, a template that parses in MiniJinja); the setup sets no `approvalMode`.
/// `prefix` goes before the field names in the error (`prepared.` in a manifest).
pub fn check_template(
    prefix: &str,
    prompt: &str,
    syntax: TemplateSyntax,
    choice: Option<&ChoicePatch>,
) -> Result<(), String> {
    if prompt.trim().is_empty() {
        return Err(format!("`{prefix}prompt` is empty"));
    }
    let chars = prompt.chars().count();
    if chars > MAX_PROMPT_CHARS {
        return Err(format!(
            "`{prefix}prompt` has {chars} characters; at most {MAX_PROMPT_CHARS}"
        ));
    }
    template_info(prompt, syntax).map_err(|e| format!("`{prefix}prompt`: {e}"))?;
    choice.map_or(Ok(()), |c| check_setup(prefix, c))
}

/// The names a stored template spells out, once it checks: a legacy one is checked by its own
/// reader (its errors name the brace), then converted and checked as MiniJinja, and its facts
/// are its placeholders; a MiniJinja one is checked as it is.
pub fn template_info(prompt: &str, syntax: TemplateSyntax) -> Result<TemplateInfo, String> {
    template_check(prompt, syntax).map_err(|e| e.to_string())
}

/// [`template_info`] with the error's line kept apart, for the editor's live check.
pub fn template_check(prompt: &str, syntax: TemplateSyntax) -> Result<TemplateInfo, TemplateError> {
    let facts = if syntax.is_legacy() {
        Some(placeholders(prompt).map_err(|e| TemplateError::new(None, e))?)
    } else {
        None
    };
    let mut info = check_as(prompt, syntax)?;
    if let Some(facts) = facts {
        info.fact = facts.into_iter().map(str::to_owned).collect();
    }
    Ok(info)
}

/// The refusal of a plugin's preset `entry` that names `env.<name>` (wiki: Prepared
/// conversations, Security), whether its manifest or the person's change of it names it.
pub fn env_refusal(entry: &str, plugin: &str, name: &str) -> String {
    format!(
        "prepared conversation {entry} of plugin {plugin} uses env.{name}: only your own \
         prepared conversations may read your machine's variables"
    )
}

/// Checks a preset's setup: it sets no `approvalMode`, which is not part of a setup.
pub fn check_setup(prefix: &str, choice: &ChoicePatch) -> Result<(), String> {
    if choice.approval_mode.is_some() {
        return Err(format!(
            "`{prefix}choice` takes `agent`, `provider`, `model` and `effort`, \
             not `approvalMode`"
        ));
    }
    Ok(())
}

/// Checks a place a person's preset names (or a place row, `place:<place>`): the forms a
/// `shell.menu` entry may use, but [`CONVERSATION_ITEM_PLACE`], which takes no preset.
pub fn check_preset_place(place: &str) -> Result<(), String> {
    if place == CONVERSATION_ITEM_PLACE {
        return Err(format!(
            "the place {CONVERSATION_ITEM_PLACE:?} takes no preset: a conversation's menu \
             draws only a plugin's `handler`, `command` and `copy` items"
        ));
    }
    super::slots::check_place(place)
}

/// The facts of a place the core knows without any manifest (`start`, `conversation/message`,
/// `conversation/item`, a tab's or a pane's title), [`ALWAYS_FACTS`] included; `None` for a
/// pane's item or an owner-named menu, whose facts its owner declares.
pub fn core_place_facts(place: &str) -> Option<BTreeSet<&str>> {
    let own = core_facts(place)??;
    Some(ALWAYS_FACTS.into_iter().chain(own).collect())
}

/// The facts of a core place, without [`ALWAYS_FACTS`]: `None` when `place` is an owner-named
/// menu, `Some(None)` for a pane's item (its view sets the row's `menuContext`).
fn core_facts(place: &str) -> Option<Option<Vec<&'static str>>> {
    if place == START_PLACE || place == NEW_MENU_PLACE {
        Some(Some(Vec::new()))
    } else if place == "conversation/message" {
        Some(Some(vec!["conversation", "message", "role"]))
    } else if place == CONVERSATION_ITEM_PLACE {
        Some(Some(CONVERSATION_ITEM_FACTS.to_vec()))
    } else if place.starts_with("tab:") {
        Some(Some(vec!["tab"]))
    } else {
        place
            .strip_prefix("pane:")
            .map(|pane| (!pane.ends_with("/item")).then(|| vec!["pane"]))
    }
}

/// The facts `place` is known to give, [`ALWAYS_FACTS`] included, or `None` when the reader
/// cannot know them: a pane's item (its view sets the row's `menuContext`), or another
/// plugin's menu (declared in that plugin's manifest).
pub fn place_facts<'a>(
    place: &'a str,
    plugin: &PluginId,
    offer: &'a BTreeMap<String, OfferEntry>,
) -> Option<BTreeSet<&'a str>> {
    let own: Vec<&str> = match core_facts(place) {
        Some(facts) => facts?,
        None => {
            let (owner, name) = place.split_once('.')?;
            let entry = offer.get(name).filter(|_| owner == plugin.as_str())?;
            if entry.kind != SlotKind::Menu {
                return None;
            }
            entry.context.keys().map(String::as_str).collect()
        }
    };
    Some(ALWAYS_FACTS.into_iter().chain(own).collect())
}

/// Every placeholder of a preset at a place whose facts are known names one of them.
pub(super) fn check_place_facts(
    plugin: &PluginId,
    offer: &BTreeMap<String, OfferEntry>,
    contribute: &Contributions,
) -> Result<(), String> {
    for (i, m) in contribute.menus.iter().enumerate() {
        let Some(p) = &m.prepared else { continue };
        let places: Vec<&str> = m.each_place().collect();
        let info = template_info(&p.prompt, p.syntax)?;
        let lacking = lacking_facts(&places, &info.fact, |place| {
            place_facts(place, plugin, offer)
        });
        if let Some(refused) = refused_everywhere(&places, &lacking) {
            let gives: Vec<&str> = place_facts(&refused.place, plugin, offer)
                .into_iter()
                .flatten()
                .collect();
            return Err(format!(
                "contribute[\"shell.menu\"][{i}]: `prepared.prompt` names {{{}}}, which the place \
                 {:?} does not give; it gives {}",
                refused.facts[0],
                refused.place,
                gives.join(", ")
            ));
        }
    }
    Ok(())
}

/// A place that lacks facts a template names: the item is greyed there ("needs fact").
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct PlaceNeeds {
    /// The place.
    pub place: String,
    /// The facts the template names that it does not give, sorted.
    pub facts: Vec<String>,
}

/// For each of `places` whose facts `facts_of` knows, the `names` it does not give; a place
/// that lacks none, or whose facts are not known, is left out.
pub fn lacking_facts<'a>(
    places: &[&'a str],
    names: &BTreeSet<String>,
    facts_of: impl Fn(&'a str) -> Option<BTreeSet<&'a str>>,
) -> Vec<PlaceNeeds> {
    places
        .iter()
        .filter_map(|&place| {
            let facts = facts_of(place)?;
            let facts: Vec<String> = names
                .iter()
                .filter(|n| !facts.contains(n.as_str()))
                .cloned()
                .collect();
            (!facts.is_empty()).then(|| PlaceNeeds {
                place: place.to_owned(),
                facts,
            })
        })
        .collect()
}

/// The first of `lacking` when the preset is offered nowhere: every one of `places` lacks a
/// fact. A preset some place serves in full is kept, greyed at the others.
pub fn refused_everywhere<'a>(
    places: &[&str],
    lacking: &'a [PlaceNeeds],
) -> Option<&'a PlaceNeeds> {
    (!places.is_empty() && lacking.len() == places.len())
        .then(|| lacking.first())
        .flatten()
}

/// A plugin's preset names no `env.*`: only the person's own prepared conversations may read
/// the machine's environment variables.
pub(super) fn check_no_env(plugin: &PluginId, contribute: &Contributions) -> Result<(), String> {
    for m in &contribute.menus {
        let Some(p) = &m.prepared else { continue };
        let info = template_info(&p.prompt, p.syntax)?;
        if let Some(name) = info.env.first() {
            return Err(env_refusal(&m.id, plugin.as_str(), name));
        }
    }
    Ok(())
}
