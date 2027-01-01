//! What each edit of a `papote.set_prepared` call does to the merged list: its verb, the fields
//! it changes now and after, its prompt after and the env variables that prompt reads. Values
//! are compared whole ([`Val::text`]); only the card cuts them when it shows them
//! ([`Val::shown`]), so a change past the cut is still a change.

use crate::card_text::{code_span, cut, visible};
use crate::prepared_template::TemplateSyntax;
use crate::presets::merge::{PreparedPreset, PresetList};
use crate::presets::{OWN, PresetChange, PresetEdit, PresetId};
use serde_json::json;
use std::collections::BTreeMap;

/// Most characters of a short value on the card (a title is at most 120).
const SHORT_CAP: usize = 160;
/// Most characters of a long value on the card (the inputs, the setup, as JSON).
const LONG_CAP: usize = 2_000;

/// What an edit does to its preset.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Verb {
    /// A new preset of the person's own.
    Add,
    /// A preset changed, whether it is hidden unchanged.
    Change,
    /// A preset hidden (perhaps changed too).
    Hide,
    /// A hidden preset offered again (perhaps changed too).
    Show,
    /// The merged preset is the same after.
    Same,
    /// A place's wand button hidden.
    HideWand,
    /// A place's wand button shown again.
    ShowWand,
}

impl Verb {
    /// The verb as the card and the result write it.
    pub fn word(self) -> &'static str {
        match self {
            Verb::Add => "Add",
            Verb::Change => "Change",
            Verb::Hide => "Hide",
            Verb::Show => "Show again",
            Verb::Same => "No change to",
            Verb::HideWand => "Hide the wand button at",
            Verb::ShowWand => "Show the wand button again at",
        }
    }
}

/// A field's value: text a preset holds (shown in a code span, cut to `cap` on the card), or
/// a word of the card's own (`none`, `yes`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Val {
    /// The whole value: what is compared.
    pub text: String,
    /// Whether it is the preset's text rather than a word of the card's.
    pub code: bool,
    /// Most characters the card shows of it.
    pub cap: usize,
}

impl Val {
    fn code(text: impl Into<String>, cap: usize) -> Self {
        Self {
            text: text.into(),
            code: true,
            cap,
        }
    }

    fn word(text: impl Into<String>) -> Self {
        Self {
            text: text.into(),
            code: false,
            cap: usize::MAX,
        }
    }

    /// As the card writes it: fenced, one line, hidden characters as escapes, and cut to its
    /// cap unless `full`.
    pub fn shown(&self, full: bool) -> String {
        if !self.code {
            return self.text.clone();
        }
        let text = if full {
            self.text.clone()
        } else {
            cut(&self.text, self.cap)
        };
        code_span(&one_line(&text))
    }

    /// Whether the card cuts it.
    pub fn is_cut(&self) -> bool {
        self.code && self.text.chars().count() > self.cap
    }
}

/// One field: its name, its value now (`None` for a new preset) and after, and whether the
/// value after is the plugin's own (the person's change of it dropped).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Field {
    /// The field, as the card names it (`title`, `setup`).
    pub name: &'static str,
    /// Its value now; `None` for a new preset.
    pub now: Option<Val>,
    /// Its value after.
    pub after: Val,
    /// The value after is the plugin's own.
    pub plugins: bool,
}

/// One edit as the card and the result tell it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Described {
    /// What it does.
    pub verb: Verb,
    /// The preset (the id an added one gets), or the place row.
    pub id: PresetId,
    /// Its title after, one line; empty for a place row.
    pub title: String,
    /// The fields it changes ([`Field`]), the prompt aside.
    pub fields: Vec<Field>,
    /// The prompt after, hidden characters as escapes, when the edit changes it (or adds the
    /// preset).
    pub prompt: Option<String>,
    /// Whether that prompt is the plugin's own, the person's change of it dropped.
    pub prompt_plugins: bool,
    /// Whether that prompt is MiniJinja.
    pub jinja: bool,
    /// The env variables the prompt after reads, by name.
    pub env: Vec<String>,
}

/// `text` on one line: line breaks and tabs as spaces, hidden characters as escapes.
pub(super) fn one_line(text: &str) -> String {
    visible(&text.replace(['\n', '\r', '\t'], " "))
}

/// The fields of `p` compared, with whether the person's change `change` sets each (what a
/// plugin's preset falls back from).
fn fields_of(p: &PreparedPreset, change: Option<&PresetChange>) -> Vec<(&'static str, Val, bool)> {
    let set = |f: fn(&PresetChange) -> bool| change.is_some_and(f);
    let inputs = if p.inputs.is_empty() {
        Val::word("none")
    } else {
        Val::code(json!(p.inputs).to_string(), LONG_CAP)
    };
    let setup = p.choice.as_ref().map_or_else(
        || Val::word("the workspace's defaults"),
        |c| Val::code(json!(c).to_string(), LONG_CAP),
    );
    let icon = p
        .icon
        .as_deref()
        .map_or_else(|| Val::word("the wand"), |i| Val::code(i, SHORT_CAP));
    let order = Val::word(p.order.map_or_else(|| "none".to_owned(), |o| o.to_string()));
    let hidden = Val::word(if p.hidden { "yes" } else { "no" });
    vec![
        (
            "title",
            Val::code(p.title.as_str(), SHORT_CAP),
            set(|c| c.title.is_some()),
        ),
        ("places", Val::code(p.places.join(", "), SHORT_CAP), true),
        ("icon", icon, set(|c| c.icon.is_some())),
        ("inputs", inputs, set(|c| c.inputs.is_some())),
        ("setup", setup, set(|c| c.choice.is_some())),
        ("hidden", hidden, true),
        ("order", order, true),
    ]
}

/// What each of `edits` does, in order: the merged list `before` the call and `after` it,
/// `after_saved` the rows after, `added` the ids the added presets get, in order.
pub fn describe(
    edits: &[PresetEdit],
    added: &[PresetId],
    before: &PresetList,
    after: &PresetList,
    after_saved: &BTreeMap<PresetId, PresetChange>,
) -> Vec<Described> {
    fn find<'a>(list: &'a PresetList, id: &PresetId) -> Option<&'a PreparedPreset> {
        list.presets.iter().find(|p| &p.id == id)
    }
    let mut adds = added.iter();
    let mut out = Vec::with_capacity(edits.len());
    for edit in edits {
        let Some(id) = edit.id.as_ref().or_else(|| adds.next()) else {
            continue;
        };
        if let Some(place) = id.place() {
            let was = before.wand_hidden.iter().any(|w| w == place);
            let is = after.wand_hidden.iter().any(|w| w == place);
            let verb = match (was, is) {
                (false, true) => Verb::HideWand,
                (true, false) => Verb::ShowWand,
                _ => Verb::Same,
            };
            out.push(place_row(verb, id.clone()));
            continue;
        }
        let Some(now_after) = find(after, id) else {
            continue;
        };
        let now = edit.id.as_ref().and_then(|id| find(before, id));
        out.push(preset_row(now, now_after, after_saved.get(id)));
    }
    out
}

fn place_row(verb: Verb, id: PresetId) -> Described {
    Described {
        verb,
        id,
        title: String::new(),
        fields: Vec::new(),
        prompt: None,
        prompt_plugins: false,
        jinja: false,
        env: Vec::new(),
    }
}

/// A field a new preset holds at its default: left out of an Add.
fn is_default(name: &str, value: &Val) -> bool {
    !value.code
        && matches!(
            (name, value.text.as_str()),
            ("hidden", "no") | ("order", "none") | ("icon", "the wand") | ("inputs", "none")
        )
}

fn preset_row(
    now: Option<&PreparedPreset>,
    after: &PreparedPreset,
    change: Option<&PresetChange>,
) -> Described {
    let lent = after.plugin != OWN;
    let after_fields = fields_of(after, change);
    let fields: Vec<Field> = match now {
        None => after_fields
            .into_iter()
            .filter(|(name, v, _)| !is_default(name, v))
            .map(|(name, v, _)| Field {
                name,
                now: None,
                after: v,
                plugins: false,
            })
            .collect(),
        Some(now) => fields_of(now, None)
            .into_iter()
            .zip(after_fields)
            .filter(|((_, a, _), (_, b, _))| a != b)
            .map(|((name, a, _), (_, b, set))| Field {
                name,
                now: Some(a),
                after: b,
                plugins: lent && !set,
            })
            .collect(),
    };
    let prompt_changed = now.is_none_or(|n| (&n.prompt, n.syntax) != (&after.prompt, after.syntax));
    let verb = match now {
        None => Verb::Add,
        Some(n) if !n.hidden && after.hidden => Verb::Hide,
        Some(n) if n.hidden && !after.hidden => Verb::Show,
        Some(_) if fields.is_empty() && !prompt_changed => Verb::Same,
        Some(_) => Verb::Change,
    };
    Described {
        verb,
        id: after.id.clone(),
        title: one_line(&after.title),
        fields,
        prompt: prompt_changed.then(|| visible(&after.prompt)),
        prompt_plugins: lent && now.is_some() && change.is_none_or(|c| c.prompt.is_none()),
        jinja: after.syntax == TemplateSyntax::Jinja,
        env: after.uses.env.clone(),
    }
}

/// The env variables the prompts of `described` read, by name, each once.
pub fn env_names(described: &[Described]) -> Vec<String> {
    let mut names: Vec<String> = described.iter().flat_map(|d| d.env.clone()).collect();
    names.sort();
    names.dedup();
    names
}
