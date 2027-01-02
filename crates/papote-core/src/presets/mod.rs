//! The person's prepared-conversation presets in a workspace (wiki: Prepared conversations, The
//! person's presets): their own, and their changes to a plugin's (an override of its title,
//! icon, prompt or setup, hiding it, its order).
//!
//! Kept **per workspace**, in Papote's database, never in a workspace folder: a prompt and a
//! model are a person's taste. Only what the person set is stored ([`PresetChange`], by
//! [`PresetId`]); what Settings and the wand show is the merge of that with the presets the
//! workspace's plugins ship ([`merge::merge`]). The shape of an override follows the keymap's
//! ([`crate::keymap`]): only the fields that differ are kept, a plugin update does not move an
//! overridden field, and a change whose plugin is gone is kept (the plugin may return).
//!
//! Invariants of what is stored: an own preset (`own.<n>`) has a valid `place`, a `title` and
//! a `prompt` that pass [`crate::plugin::prepared::check_template`]; an override has no
//! `place`, and holds at least one field (a change that sets nothing is removed instead).

pub mod inputs;
pub mod merge;
pub mod upgrade;

use crate::choice::ChoicePatch;
use crate::plugin::names::{PluginId, check_entry_id};
use crate::plugin::prepared::{
    check_inputs_used, check_preset_place, check_setup, check_template, core_place_facts,
    lacking_facts, refused_everywhere, template_info,
};
use crate::prepared_template::TemplateSyntax;
use inputs::{PresetInput, check_inputs};
use serde::{Deserialize, Serialize};
use std::fmt;
use ts_rs::TS;

/// The source of the person's own presets, as the `{plugin}` fact and the first part of their
/// ids show it. No plugin may take it as its id ([`crate::plugin::names::RESERVED_IDS`]).
pub const OWN: &str = "own";

/// Most presets one `prepared.set`, `prepared.reset` or `prepared.delete` names.
pub const MAX_CHANGE: usize = 200;

/// Most presets of the person's own in one workspace.
pub const MAX_OWN: usize = 200;

/// The longest title, in characters.
pub const MAX_TITLE_CHARS: usize = 120;

/// The longest icon name, in characters.
pub const MAX_ICON_CHARS: usize = 64;

/// The prefix of the id of a **place row**: what the person set for a place, not for a preset
/// (`place:<place>`, for now whether its wand button shows).
pub const PLACE_PREFIX: &str = "place:";

/// A preset's id: `<plugin>.<entry id>` for a plugin's (its `shell.menu` entry), `own.<n>` for
/// one of the person's own, `n` from 1, numbered within the workspace. `place:<place>` is the
/// id of a place row, kept in the same table but never a preset: [`PresetId::place`] tells.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, TS)]
#[ts(export)]
pub struct PresetId(String);

impl PresetId {
    /// Checks the form: `own.<n>` (`n` a number from 1, no leading zero) or a plugin id and a
    /// bare entry id.
    pub fn parse(id: &str) -> Result<Self, String> {
        let bad = |why: String| format!("preset id {id:?}: {why}");
        if let Some(place) = id.strip_prefix(PLACE_PREFIX) {
            check_preset_place(place).map_err(bad)?;
            return Ok(Self(id.to_owned()));
        }
        let (source, rest) = id
            .split_once('.')
            .ok_or_else(|| bad("must be <plugin>.<entry> or own.<n>".into()))?;
        if source == OWN {
            let n: u32 = rest
                .parse()
                .ok()
                .filter(|n: &u32| *n >= 1 && n.to_string() == rest)
                .ok_or_else(|| bad("own.<n> takes a number from 1".into()))?;
            return Ok(Self::own(n));
        }
        PluginId::parse(source).map_err(bad)?;
        check_entry_id(rest).map_err(bad)?;
        Ok(Self(id.to_owned()))
    }

    /// The id of the person's own preset number `n`.
    pub fn own(n: u32) -> Self {
        Self(format!("{OWN}.{n}"))
    }

    /// The id of `plugin`'s preset `entry` (a `shell.menu` entry id of a read manifest).
    pub fn of_plugin(plugin: &str, entry: &str) -> Self {
        Self(format!("{plugin}.{entry}"))
    }

    /// The id of the row of `place` (which must pass [`check_preset_place`]).
    pub fn of_place(place: &str) -> Self {
        Self(format!("{PLACE_PREFIX}{place}"))
    }

    /// The place of a place row; `None` for a preset's id.
    pub fn place(&self) -> Option<&str> {
        self.0.strip_prefix(PLACE_PREFIX)
    }

    /// The number of the person's own preset; `None` for a plugin's.
    pub fn own_number(&self) -> Option<u32> {
        self.0
            .strip_prefix(OWN)
            .and_then(|r| r.strip_prefix('.'))
            .and_then(|n| n.parse().ok())
    }

    /// The id as text.
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for PresetId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl<'de> Deserialize<'de> for PresetId {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let s = String::deserialize(d)?;
        Self::parse(&s).map_err(serde::de::Error::custom)
    }
}

/// What the person set for one preset in a workspace, as stored and as `prepared.set` takes
/// it: the whole of an own preset, or the fields of a plugin's they changed.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[ts(export)]
pub struct PresetChange {
    /// The single place of a preset stored before `places`: read, never written
    /// ([`PresetChange::upgraded`] turns it into a list of one). Shells that predate `places`
    /// still send it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub place: Option<String>,
    /// Where it is offered, one or more (`files.tree-row`, `start`, `new-menu`…): required for
    /// an own preset (this or `place`), never set on a plugin's, whose places are its
    /// manifest's.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub places: Option<Vec<String>>,
    /// The inputs of the Start dialog (`input.<name>` in the template). On a plugin's preset
    /// it replaces the shipped ones whole.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub inputs: Option<Vec<PresetInput>>,
    /// The label, in the menu and in Settings.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub title: Option<String>,
    /// An icon name of the shell's set; absent: the wand.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub icon: Option<String>,
    /// The template, with `{fact}` placeholders (MiniJinja when `syntax` says `"jinja"`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub prompt: Option<String>,
    /// Which language `prompt` is in; absent: the `{fact}` one, converted on read. It goes with
    /// `prompt`: a change with no `prompt` has none.
    #[serde(default, skip_serializing_if = "TemplateSyntax::is_legacy")]
    #[ts(optional, as = "Option<TemplateSyntax>")]
    pub syntax: TemplateSyntax,
    /// The setup (`agent`, `provider`, `model`, `effort`). On a plugin's preset it replaces
    /// the shipped setup whole: `{}` means the workspace's defaults.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub choice: Option<ChoicePatch>,
    /// Kept in Settings, not offered in the menu or by the wand.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    #[ts(optional, as = "Option<bool>")]
    pub hidden: bool,
    /// Its rank among the presets of its place, lowest first; absent: after the ranked ones,
    /// by `group` then `priority`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub order: Option<u32>,
    /// Only on a place row (`place:<place>`): the place's wand button is hidden. The right-click
    /// items follow the presets, not this.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    #[ts(optional, as = "Option<bool>")]
    pub wand_hidden: bool,
}

impl PresetChange {
    /// Whether it changes nothing: an override left like this is removed.
    pub fn is_empty(&self) -> bool {
        *self == Self::default()
    }

    /// The places it names: `places`, else the lone legacy `place`.
    pub fn each_place(&self) -> Vec<&str> {
        match (&self.places, &self.place) {
            (Some(places), _) => places.iter().map(String::as_str).collect(),
            (None, Some(place)) => vec![place.as_str()],
            (None, None) => Vec::new(),
        }
    }

    /// Without its title, icon, prompt, inputs and setup: what **Reset** leaves (hidden and
    /// order).
    pub fn reset(self) -> Self {
        Self {
            hidden: self.hidden,
            order: self.order,
            ..Self::default()
        }
    }
}

/// One edit of `prepared.set`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[ts(export)]
pub struct PresetEdit {
    /// The preset: `own.<n>` (replaced whole) or `<plugin>.<entry>` (the person's change of
    /// it); absent: a new preset of the person's own, given the next `own.<n>`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub id: Option<PresetId>,
    /// An own preset whole (`place`, `title` and `prompt` required), or the fields of a
    /// plugin's the person sets, with `hidden` and `order` (a field equal to the shipped
    /// one is not kept).
    pub preset: PresetChange,
}

/// One change of a workspace's stored presets, written in one transaction.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PresetRows {
    /// Each replaces the row of its id.
    pub set: Vec<(PresetId, PresetChange)>,
    /// New presets of the person's own: each becomes `own.<n>`, numbered after the highest
    /// own number the workspace holds, in order.
    pub add: Vec<PresetChange>,
    /// Rows that go; one not there is no error.
    pub remove: Vec<PresetId>,
}

/// The number the next own preset gets after `ids`: one more than the highest.
pub fn next_own<'a>(ids: impl IntoIterator<Item = &'a PresetId>) -> u32 {
    ids.into_iter()
        .filter_map(PresetId::own_number)
        .max()
        .map_or(1, |n| n.saturating_add(1))
}

/// Most places one own preset is offered at.
pub const MAX_PLACES: usize = 8;

/// Checks an own preset: one or more valid places, a title, a prompt, declared inputs the
/// prompt may name, and facts that some place gives in full (a place that lacks one is greyed
/// there; an owner-named menu's facts are its owner's: the shell checks those live).
pub fn check_own(change: &PresetChange) -> Result<(), String> {
    if change.place.is_some() && change.places.is_some() {
        return Err("sets `place` and `places`: use `places`".into());
    }
    let places = change.each_place();
    if places.is_empty() || places.len() > MAX_PLACES {
        return Err(format!(
            "a preset of your own needs 1 to {MAX_PLACES} `places`"
        ));
    }
    for (i, place) in places.iter().enumerate() {
        if places[..i].contains(place) {
            return Err(format!("`places` names {place:?} twice"));
        }
        check_preset_place(place)?;
    }
    if change.wand_hidden {
        return Err("`wandHidden` belongs to a place, not a preset".into());
    }
    if change.title.is_none() {
        return Err("a preset of your own needs a `title`".into());
    }
    let prompt = change
        .prompt
        .as_deref()
        .ok_or("a preset of your own needs a `prompt`")?;
    check_fields(change)?;
    check_inputs_used(
        "",
        prompt,
        change.syntax,
        change.inputs.as_deref().unwrap_or_default(),
    )?;
    let info = template_info(prompt, change.syntax)?;
    let lacking = lacking_facts(&places, &info.fact, core_place_facts);
    if let Some(r) = refused_everywhere(&places, &lacking) {
        return Err(format!(
            "`prompt` names {{{}}}, which the place {:?} does not give",
            r.facts[0], r.place
        ));
    }
    Ok(())
}

/// Checks a change of a plugin's preset: no `place` or `places`, and each field it sets well
/// formed.
pub fn check_override(change: &PresetChange) -> Result<(), String> {
    if change.wand_hidden {
        return Err("`wandHidden` belongs to a place, not a preset".into());
    }
    if change.place.is_some() || change.places.is_some() {
        return Err("a plugin's preset keeps its `places`".into());
    }
    check_fields(change)?;
    change.inputs.as_deref().map_or(Ok(()), |i| {
        check_inputs(i).map_err(|e| format!("`inputs`: {e}"))
    })
}

/// Checks the change of a place row: only `wandHidden` may be set. `false` is the default, so
/// that row is removed instead of kept.
pub fn check_place_row(change: &PresetChange) -> Result<(), String> {
    let only_wand = PresetChange {
        wand_hidden: change.wand_hidden,
        ..PresetChange::default()
    };
    if *change != only_wand {
        return Err("a place takes only `wandHidden`".into());
    }
    Ok(())
}

/// The fields any change may set: a title that is not blank, an icon name, a template.
fn check_fields(change: &PresetChange) -> Result<(), String> {
    if let Some(title) = &change.title {
        let chars = title.chars().count();
        if title.trim().is_empty() || chars > MAX_TITLE_CHARS {
            return Err(format!(
                "`title` must be 1 to {MAX_TITLE_CHARS} characters, not blank"
            ));
        }
    }
    if let Some(icon) = &change.icon {
        let ok = !icon.is_empty()
            && icon.len() <= MAX_ICON_CHARS
            && icon
                .chars()
                .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-');
        if !ok {
            return Err(format!("`icon` {icon:?} must be an icon name (`wand`)"));
        }
    }
    if let Some(prompt) = &change.prompt {
        check_template("", prompt, change.syntax, None)?;
    } else if !change.syntax.is_legacy() {
        return Err("`syntax` goes with a `prompt`".into());
    }
    change
        .choice
        .as_ref()
        .map_or(Ok(()), |c| check_setup("", c))
}

#[cfg(test)]
mod places_tests;
#[cfg(test)]
mod syntax_tests;
#[cfg(test)]
pub(crate) mod tests;
