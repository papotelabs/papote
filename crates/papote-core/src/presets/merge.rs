//! What `prepared.list` answers: the presets of a workspace's plugins with the person's changes,
//! then the person's own, each flagged with what of its setup the workspace lacks (wiki:
//! Prepared conversations, Errors: such a preset still opens, with the workspace's defaults).
//! Pure: the caller reads the plugins' snapshot, the stored changes and the choice options.

use super::inputs::PresetInput;
use super::upgrade::jinja_form;
use super::{OWN, PresetChange, PresetId};
use crate::choice::{ChoiceOptions, ChoicePatch};
use crate::plugin::prepared::{PlaceNeeds, core_place_facts, lacking_facts, template_info};
use crate::plugin::slots::MenuEntry;
use crate::plugin::view::PluginsSnapshot;
use crate::plugin::when::When;
use crate::prepared_template::{TemplateSyntax, TemplateUses};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use ts_rs::TS;

/// One preset as Settings, the menu and the wand use it, the person's changes applied.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct PreparedPreset {
    /// `<plugin>.<entry id>` or `own.<n>`.
    pub id: PresetId,
    /// The plugin that shipped it, or `own`: the `{plugin}` fact.
    pub plugin: String,
    /// The first of `places`: the field shells read before `places` existed, kept until they
    /// read the list.
    pub place: String,
    /// Where it is offered, one or more.
    pub places: Vec<String>,
    /// The label.
    pub title: String,
    /// An icon name; absent: the wand.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub icon: Option<String>,
    /// The template, in `syntax`.
    pub prompt: String,
    /// Which language `prompt` is in: `legacy` (`{fact}`) or `jinja`.
    pub syntax: TemplateSyntax,
    /// The inputs the Start dialog asks for.
    pub inputs: Vec<PresetInput>,
    /// Whether it opens the Start dialog (and sends at once): it has inputs or names `env.*`.
    /// Otherwise it opens unsent in the composer.
    pub needs_dialog: bool,
    /// The places that lack a fact the template names: greyed there ("needs fact"). Only places
    /// whose facts the core knows are listed.
    pub needs: Vec<PlaceNeeds>,
    /// The names the template spells out, per namespace, sorted; empty when it does not check.
    #[serde(default)]
    pub uses: TemplateUses,
    /// The setup; absent: the workspace's defaults.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub choice: Option<ChoicePatch>,
    /// The manifest's `group` (a plugin's preset only): the default order, with `priority`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub group: Option<String>,
    /// The manifest's `priority`, higher first; 0 for an own preset.
    pub priority: i32,
    /// The manifest's `when` (a plugin's preset only).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub when: Option<When>,
    /// Hidden by the person: in Settings, not in the menu or the wand.
    pub hidden: bool,
    /// The person's rank among the presets of its place; absent: none set.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub order: Option<u32>,
    /// A plugin's preset the person changed (title, icon, prompt or setup): **Edited**.
    pub edited: bool,
    /// What of the setup the workspace lacks; each is left out at click time, the workspace's
    /// default used instead, and Settings flags the row.
    pub missing: Vec<MissingSetup>,
}

/// A setup field naming what the workspace does not have.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct MissingSetup {
    /// Which field.
    pub field: SetupField,
    /// The value it names.
    pub value: String,
}

/// A field of a setup that names something of the workspace.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "kebab-case")]
#[ts(export)]
pub enum SetupField {
    /// An agent not available in the workspace.
    Agent,
    /// A provider not configured.
    Provider,
    /// A model its provider (the named one, else the default) does not offer.
    Model,
}

/// A change of a plugin's preset whose plugin is not added or not found now: kept, and shown
/// dimmed in Settings (the plugin may return).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct GonePreset {
    /// `<plugin>.<entry id>`.
    pub id: PresetId,
    /// What the person set.
    pub change: PresetChange,
}

/// The merged list of a workspace.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct PresetList {
    /// The plugins' presets, by plugin id then manifest order, then the person's own by number.
    pub presets: Vec<PreparedPreset>,
    /// Changes of presets no plugin of the workspace ships now, by id.
    pub gone: Vec<GonePreset>,
    /// The places whose wand button the person hid (place rows), sorted.
    pub wand_hidden: Vec<String>,
}

/// The presets a plugin of the workspace ships, by id: each plugin's `shell.menu` entries with
/// `prepared` (a plugin not added has none in the snapshot).
pub fn plugin_presets(plugins: &PluginsSnapshot) -> BTreeMap<PresetId, (&str, &MenuEntry)> {
    plugins
        .views()
        .flat_map(|v| v.menus.iter().map(move |m| (v.id.as_str(), m)))
        .filter(|(_, m)| m.prepared.is_some())
        .map(|(plugin, m)| (PresetId::of_plugin(plugin, &m.id), (plugin, m)))
        .collect()
}

/// `change` without what equals the shipped preset `entry`: only the fields that differ are
/// kept, so a plugin update moves every field the person left alone.
pub fn narrow(mut change: PresetChange, entry: &MenuEntry) -> PresetChange {
    let Some(shipped) = &entry.prepared else {
        return change;
    };
    if change.title == entry.title {
        change.title = None;
    }
    if change.icon == entry.icon {
        change.icon = None;
    }
    // The list shows a legacy prompt converted: saved back unchanged, it is no change.
    let same_prompt = change.prompt.as_ref().is_some_and(|p| {
        (*p == shipped.prompt && change.syntax == shipped.syntax)
            || (change.syntax == TemplateSyntax::Jinja
                && jinja_form(&shipped.prompt, shipped.syntax).as_ref() == Some(p))
    });
    if same_prompt {
        change.prompt = None;
        change.syntax = TemplateSyntax::default();
    }
    if change.inputs.as_deref() == Some(shipped.inputs.as_slice()) {
        change.inputs = None;
    }
    if change.choice == shipped.choice
        || (change.choice.as_ref().is_some_and(is_default) && shipped.choice.is_none())
    {
        change.choice = None;
    }
    change
}

fn is_default(c: &ChoicePatch) -> bool {
    *c == ChoicePatch::default()
}

/// The merged list: the plugins' presets with the person's changes, then the person's own.
pub fn merge(
    plugins: &PluginsSnapshot,
    saved: &BTreeMap<PresetId, PresetChange>,
    options: &ChoiceOptions,
) -> PresetList {
    let mut out = PresetList::default();
    // In manifest order, which the map of [`plugin_presets`] (by id) would lose.
    for view in plugins.views() {
        for entry in view.menus.iter().filter(|m| m.prepared.is_some()) {
            let id = PresetId::of_plugin(&view.id, &entry.id);
            let change = saved.get(&id);
            out.presets
                .push(of_plugin(id, &view.id, entry, change, options));
        }
    }
    let shipped: BTreeSet<&PresetId> = out.presets.iter().map(|p| &p.id).collect();
    out.gone = saved
        .iter()
        .filter(|(id, _)| {
            id.own_number().is_none() && id.place().is_none() && !shipped.contains(id)
        })
        .map(|(id, change)| GonePreset {
            id: id.clone(),
            change: change.clone(),
        })
        .collect();
    let mut own: Vec<(u32, &PresetId, &PresetChange)> = saved
        .iter()
        .filter_map(|(id, c)| id.own_number().map(|n| (n, id, c)))
        .collect();
    own.sort_by_key(|(n, _, _)| *n);
    out.presets.extend(
        own.into_iter()
            .map(|(_, id, change)| of_own(id.clone(), change, options)),
    );
    out.wand_hidden = saved
        .iter()
        .filter(|(_, c)| c.wand_hidden)
        .filter_map(|(id, _)| id.place().map(str::to_owned))
        .collect();
    out
}

fn of_plugin(
    id: PresetId,
    plugin: &str,
    entry: &MenuEntry,
    change: Option<&PresetChange>,
    options: &ChoiceOptions,
) -> PreparedPreset {
    let empty = PresetChange::default();
    let change = change.unwrap_or(&empty);
    let shipped = entry.prepared.as_ref();
    let choice = change
        .choice
        .clone()
        .or_else(|| shipped.and_then(|p| p.choice.clone()))
        .filter(|c| !is_default(c));
    let own_prompt = change.prompt.is_some();
    PreparedPreset {
        missing: missing(choice.as_ref(), options),
        id,
        plugin: plugin.to_owned(),
        place: entry.place.clone(),
        places: entry.each_place().map(str::to_owned).collect(),
        title: change
            .title
            .clone()
            .or_else(|| entry.title.clone())
            .unwrap_or_else(|| entry.id.clone()),
        icon: change.icon.clone().or_else(|| entry.icon.clone()),
        prompt: change
            .prompt
            .clone()
            .or_else(|| shipped.map(|p| p.prompt.clone()))
            .unwrap_or_default(),
        syntax: match shipped {
            Some(p) if !own_prompt => p.syntax,
            _ => change.syntax,
        },
        inputs: change
            .inputs
            .clone()
            .or_else(|| shipped.map(|p| p.inputs.clone()))
            .unwrap_or_default(),
        needs_dialog: false,
        needs: Vec::new(),
        uses: TemplateUses::default(),
        choice,
        group: entry.group.clone(),
        priority: entry.priority,
        when: entry.when.clone(),
        hidden: change.hidden,
        order: change.order,
        edited: change.title.is_some()
            || change.icon.is_some()
            || change.prompt.is_some()
            || change.inputs.is_some()
            || change.choice.is_some(),
    }
    .derived()
}

impl PreparedPreset {
    /// With `needs`, `needs_dialog` and `uses` read off its template, places and inputs, and a
    /// legacy prompt shown converted to MiniJinja (when the conversion fits the cap; else it
    /// stays legacy). The names are read before the conversion: a legacy fact such as
    /// `{tree-row}` is a lookup MiniJinja does not list.
    fn derived(mut self) -> Self {
        let Ok(info) = template_info(&self.prompt, self.syntax) else {
            return self;
        };
        let places: Vec<&str> = self.places.iter().map(String::as_str).collect();
        self.needs = lacking_facts(&places, &info.fact, core_place_facts);
        self.needs_dialog = !self.inputs.is_empty() || !info.env.is_empty();
        self.uses = TemplateUses::from(&info);
        if let Some(converted) = jinja_form(&self.prompt, self.syntax) {
            self.prompt = converted;
            self.syntax = TemplateSyntax::Jinja;
        }
        self
    }
}

/// The preset a draft of the editor makes (Test start, the live check): `draft` over plugin
/// preset `shipped` (`(plugin, entry)`) as a change of it, else a preset of the person's own
/// with id `id`. Not checked: the caller renders or checks it.
pub fn draft_preset(
    id: PresetId,
    shipped: Option<(&str, &MenuEntry)>,
    draft: &PresetChange,
    options: &ChoiceOptions,
) -> PreparedPreset {
    match shipped {
        Some((plugin, entry)) => of_plugin(id, plugin, entry, Some(draft), options),
        None => of_own(id, draft, options),
    }
}

fn of_own(id: PresetId, change: &PresetChange, options: &ChoiceOptions) -> PreparedPreset {
    let choice = change.choice.clone().filter(|c| !is_default(c));
    let places: Vec<String> = change.each_place().into_iter().map(str::to_owned).collect();
    PreparedPreset {
        missing: missing(choice.as_ref(), options),
        plugin: OWN.to_owned(),
        place: places.first().cloned().unwrap_or_default(),
        places,
        title: change.title.clone().unwrap_or_else(|| id.to_string()),
        icon: change.icon.clone(),
        prompt: change.prompt.clone().unwrap_or_default(),
        syntax: change.syntax,
        inputs: change.inputs.clone().unwrap_or_default(),
        needs_dialog: false,
        needs: Vec::new(),
        uses: TemplateUses::default(),
        choice,
        group: None,
        priority: 0,
        when: None,
        hidden: change.hidden,
        order: change.order,
        edited: false,
        id,
    }
    .derived()
}

/// What of `choice` the workspace lacks: an agent not available, a provider not configured, a
/// model the named provider (else the default one) does not offer. Without any provider the
/// model is not judged: there is no default to compare with, and `create` refuses anyway.
pub fn missing(choice: Option<&ChoicePatch>, options: &ChoiceOptions) -> Vec<MissingSetup> {
    let Some(c) = choice else {
        return Vec::new();
    };
    let mut out = Vec::new();
    let mut flag = |field, value: &String| {
        out.push(MissingSetup {
            field,
            value: value.clone(),
        });
    };
    if let Some(agent) = &c.agent
        && !options.agents.iter().any(|a| &a.name == agent)
    {
        flag(SetupField::Agent, agent);
    }
    let named = c.provider.as_deref().and_then(|p| options.provider(p));
    if let Some(provider) = &c.provider
        && named.is_none()
    {
        flag(SetupField::Provider, provider);
    }
    if let Some(model) = &c.model
        && let Some(p) = named.or(options.providers.first())
        && !p.models.iter().any(|m| &m.id == model)
    {
        flag(SetupField::Model, model);
    }
    out
}
