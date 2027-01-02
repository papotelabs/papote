//! `plugin.json` as serde reads it, before [`super::parse`] checks it: every key the manifest
//! may hold, strict (`deny_unknown_fields`), and `settings` kept in the order the text writes
//! them ([`RawSettings`]).

use super::perms::{RawPrograms, RawTools};
use super::{Backend, ConfirmReason};
use crate::plugin::manifest_instructions::RawInstruction;
use crate::plugin::power_ui::{FrameEntry, UiSection};
use serde::Deserialize;
use serde::de::{Deserializer, MapAccess, Visitor};
use serde_json::Value;
use std::collections::BTreeMap;
use std::fmt;

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(super) struct Raw {
    #[serde(rename = "$schema", default)]
    pub(super) schema: Option<String>,
    pub(super) id: String,
    pub(super) name: String,
    #[serde(default)]
    pub(super) description: String,
    #[serde(default)]
    pub(super) category: Option<String>,
    pub(super) version: String,
    pub(super) api: u32,
    #[serde(default)]
    pub(super) papote: Option<String>,
    #[serde(default)]
    pub(super) logo: Option<String>,
    #[serde(default)]
    pub(super) icon: Option<String>,
    // Any JSON here, checked leniently by `mark::read`: a bad mark is dropped with a warning.
    #[serde(default)]
    pub(super) mark: Option<Value>,
    #[serde(default)]
    pub(super) backend: Option<Backend>,
    #[serde(default)]
    pub(super) contribute: BTreeMap<String, Vec<Value>>,
    // A list of items, or the older object: `perms::read_permissions` reads either.
    #[serde(default)]
    pub(super) permissions: Value,
    #[serde(default)]
    pub(super) programs: Option<RawPrograms>,
    // A map of tools to their size, or the older list of names: `perms::read_tools`.
    #[serde(default)]
    pub(super) tools: RawTools,
    #[serde(default)]
    pub(super) confirm: BTreeMap<String, ConfirmReason>,
    #[serde(default)]
    pub(super) settings: RawSettings,
    #[serde(default)]
    pub(super) offer: BTreeMap<String, Value>,
    #[serde(default)]
    pub(super) requires: BTreeMap<String, String>,
    #[serde(default)]
    pub(super) agents: Vec<String>,
    #[serde(default)]
    pub(super) guide: Option<String>,
    #[serde(default)]
    pub(super) note: Option<String>,
    #[serde(default)]
    pub(super) instructions: Vec<RawInstruction>,
    #[serde(default)]
    pub(super) experimental: bool,
    #[serde(default)]
    pub(super) power: bool,
    #[serde(default)]
    pub(super) ui: Option<UiSection>,
    #[serde(default)]
    pub(super) frames: BTreeMap<String, FrameEntry>,
    // The store page keys: any JSON here, checked leniently by `store_page::read` (`flatten`
    // cannot be used: serde does not combine it with `deny_unknown_fields`).
    #[serde(default)]
    pub(super) publisher: Option<Value>,
    #[serde(default)]
    pub(super) about: Option<Value>,
    #[serde(default)]
    pub(super) screenshots: Option<Value>,
    #[serde(default)]
    pub(super) keywords: Option<Value>,
    #[serde(default)]
    pub(super) homepage: Option<Value>,
    #[serde(default)]
    pub(super) repository: Option<Value>,
    #[serde(default)]
    pub(super) support: Option<Value>,
    #[serde(default)]
    pub(super) license: Option<Value>,
    #[serde(default)]
    pub(super) release_notes: Option<Value>,
}

/// The manifest's `settings` object: its entries by key (a repeated key keeps its last value,
/// as a map reads it) and its keys, each once, in the order the text first writes them, which
/// the settings page shows. Read straight from the text: going through a `serde_json::Value`
/// would sort the keys (serde_json's `preserve_order` is off).
#[derive(Default)]
pub(super) struct RawSettings {
    pub(super) entries: BTreeMap<String, Value>,
    pub(super) order: Vec<String>,
}

impl<'de> Deserialize<'de> for RawSettings {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        deserializer.deserialize_map(InOrder)
    }
}

/// Visits the `settings` object entry by entry, as the text writes them.
struct InOrder;

impl<'de> Visitor<'de> for InOrder {
    type Value = RawSettings;

    fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str("an object of settings by key")
    }

    fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<RawSettings, A::Error> {
        let mut out = RawSettings::default();
        while let Some((key, value)) = map.next_entry::<String, Value>()? {
            if !out.entries.contains_key(&key) {
                out.order.push(key.clone());
            }
            out.entries.insert(key, value);
        }
        Ok(out)
    }
}
