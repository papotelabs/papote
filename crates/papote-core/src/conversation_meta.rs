//! Metadata a plugin attaches to a conversation (wiki: Plugin runtime › Protocol,
//! `conversation.meta.*`): items shown beside the conversation in the list, first the Git
//! plugin's pull request (`pull-request`, label `#123`, state `open`).
//!
//! - **Who owns an item.** [`MetaItem::plugin`] is set by the host from the plugin whose
//!   backend asked, never from what the plugin sent ([`MetaInput`] has no such field and
//!   refuses one). A plugin sets, replaces, removes and lists its own items only.
//! - **The key.** An item is identified by its plugin and [`MetaItem::key`]: setting a key
//!   again replaces the item in place.
//! - **The limits.** At most [`ITEMS_MAX`] items per conversation and [`ITEMS_PER_PLUGIN_MAX`] per
//!   plugin; each text field and `data` has a cap below. **Every length counts UTF-16 code
//!   units**, as the shell's `string.length` does, so both sides refuse the same input; `data`'s
//!   length is that of its compact JSON text.
//! - **Actions.** An item may carry up to [`ACTIONS_MAX`] `{ id, label, command }`, `command`
//!   being one of the plugin's own `shell.command` ids, which the shell runs with the item as its
//!   argument. The host checks the command is declared by the plugin that set the item; the shell
//!   adds **Open in browser** and **Copy link** itself when the item has a `url`.
//! - **Where they live.** In the conversation's header body (`meta`), which the store keeps
//!   apart from a header's other fields: a header saved by the loop never overwrites them, only
//!   [`crate::store::ChangeSet::conversation_meta`] writes them.

use crate::ids::ConversationId;
use crate::plugin::names::PluginId;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use ts_rs::TS;

/// The prefix of the `conversation.meta.*` requests.
pub const META_PREFIX: &str = "conversation.meta.";
/// `conversation.meta.set { item, conversation? }` → `{ items }`.
pub const SET: &str = "conversation.meta.set";
/// `conversation.meta.remove { key, conversation? }` → `{ items }`, a key not there ignored.
pub const REMOVE: &str = "conversation.meta.remove";
/// `conversation.meta.list { kind?, state? }` → `{ items: [{ conversation, item }] }`.
pub const LIST: &str = "conversation.meta.list";

/// Most items on a conversation, whoever set them.
pub const ITEMS_MAX: usize = 20;
/// Most items of one plugin on a conversation.
pub const ITEMS_PER_PLUGIN_MAX: usize = 10;
/// Longest key, in UTF-16 units.
pub const KEY_MAX: usize = 200;
/// Longest kind, in UTF-16 units.
pub const KIND_MAX: usize = 40;
/// Longest label, in UTF-16 units.
pub const LABEL_MAX: usize = 40;
/// Longest state, in UTF-16 units.
pub const STATE_MAX: usize = 24;
/// Longest title, in UTF-16 units.
pub const TITLE_MAX: usize = 200;
/// Longest address, in UTF-16 units.
pub const URL_MAX: usize = 2000;
/// Longest `data`, as compact JSON text, in UTF-16 units.
pub const DATA_MAX: usize = 4096;
/// Most actions on an item.
pub const ACTIONS_MAX: usize = 4;
/// Longest action id, in UTF-16 units.
pub const ACTION_ID_MAX: usize = 32;
/// Longest action label, in UTF-16 units.
pub const ACTION_LABEL_MAX: usize = 40;
/// Longest command id, in UTF-16 units.
pub const COMMAND_MAX: usize = 64;

/// A length as the shell counts it: UTF-16 code units (JavaScript's `string.length`).
pub fn units(text: &str) -> usize {
    text.encode_utf16().count()
}

/// Why a `conversation.meta.*` request was not done.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum MetaRefusal {
    /// The params are not the request's (`-32602`).
    #[error("{0}")]
    Invalid(String),
    /// Not asked while serving a conversation's tool call, and naming no conversation of its own
    /// (`-32001`).
    #[error(
        "no conversation is calling: name the conversation of an item this plugin attached, or \
         ask while serving a conversation's tool call"
    )]
    NoCaller,
    /// The named conversation carries none of this plugin's items, or is not of its workspace
    /// (`-32001`).
    #[error("this plugin has attached nothing to that conversation")]
    NotAttached,
    /// Setting the item would pass a cap on the number of items (`-32001`).
    #[error("the conversation can hold at most {max} {what}: remove one first")]
    Full {
        /// The cap.
        max: usize,
        /// What it counts: `items` or `items of this plugin`.
        what: &'static str,
    },
    /// The core could not do it (the conversation gone, the store failing) (`-32001`).
    #[error("{0}")]
    Unavailable(String),
}

impl MetaRefusal {
    /// Whether it is the params' fault: answered `-32602` rather than `-32001`.
    pub fn is_invalid(&self) -> bool {
        matches!(self, Self::Invalid(_))
    }
}

fn invalid(why: String) -> MetaRefusal {
    MetaRefusal::Invalid(why)
}

/// An action of an item: a button of its menu.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[ts(export)]
pub struct MetaAction {
    /// Its id, unique among the item's actions: `[a-z][a-z0-9-]*`.
    pub id: String,
    /// The menu entry's text.
    pub label: String,
    /// One of the owning plugin's `shell.command` ids, run with the item as its argument.
    pub command: String,
}

/// An item a plugin attached to a conversation, as stored and as the shell receives it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct MetaItem {
    /// The plugin that owns it: set by the host.
    pub plugin: PluginId,
    /// Unique per plugin per conversation (`pr:owner/repo#123`).
    pub key: String,
    /// What it is (`pull-request`): how the shell draws it.
    pub kind: String,
    /// The pill's text (`#123`).
    pub label: String,
    /// A short state (`open`, `draft`, `merged`, `closed`, `failed`): `[a-z][a-z0-9-]*`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub state: Option<String>,
    /// Where it leads: an `http` or `https` address.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub url: Option<String>,
    /// The tooltip.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub title: Option<String>,
    /// Small facts the plugin's commands read back: a JSON object.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(type = "Record<string, unknown>", optional)]
    pub data: Option<Value>,
    /// The plugin's own actions, in the order of its menu.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[ts(as = "Option<Vec<MetaAction>>", optional)]
    pub actions: Vec<MetaAction>,
}

/// What a plugin sends to set an item: [`MetaItem`] without its owner. A `plugin` key is
/// refused, not ignored: the owner is never the plugin's to say.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct MetaInput {
    /// See [`MetaItem::key`].
    pub key: String,
    /// See [`MetaItem::kind`].
    pub kind: String,
    /// See [`MetaItem::label`].
    pub label: String,
    /// See [`MetaItem::state`].
    #[serde(default)]
    pub state: Option<String>,
    /// See [`MetaItem::url`].
    #[serde(default)]
    pub url: Option<String>,
    /// See [`MetaItem::title`].
    #[serde(default)]
    pub title: Option<String>,
    /// See [`MetaItem::data`].
    #[serde(default)]
    pub data: Option<Value>,
    /// See [`MetaItem::actions`].
    #[serde(default)]
    pub actions: Vec<MetaAction>,
}

fn visible(name: &str, text: &str, max: usize) -> Result<(), MetaRefusal> {
    let size = units(text);
    if text.trim().is_empty() || size > max {
        return Err(invalid(format!("{name} must be 1 to {max} characters")));
    }
    if text.chars().any(char::is_control) {
        return Err(invalid(format!("{name} holds a control character")));
    }
    Ok(())
}

fn slug(name: &str, text: &str, max: usize) -> Result<(), MetaRefusal> {
    let mut chars = text.chars();
    let lead = chars.next().is_some_and(|c| c.is_ascii_lowercase());
    let rest = chars.all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-');
    if !lead || !rest || units(text) > max {
        return Err(invalid(format!(
            "{name} must be 1 to {max} characters, a lower case letter then letters, digits or `-`: {text:?}"
        )));
    }
    Ok(())
}

fn check_url(url: &str) -> Result<(), MetaRefusal> {
    if units(url) > URL_MAX {
        return Err(invalid(format!("url must be at most {URL_MAX} characters")));
    }
    let parsed =
        url::Url::parse(url).map_err(|e| invalid(format!("url is not an address: {e}")))?;
    let web = matches!(parsed.scheme(), "http" | "https");
    if !web || parsed.host_str().is_none_or(str::is_empty) {
        return Err(invalid("url must be an http or https address".to_owned()));
    }
    if !parsed.username().is_empty() || parsed.password().is_some() {
        return Err(invalid("url must not hold a name or password".to_owned()));
    }
    if url.chars().any(|c| c.is_control() || c.is_whitespace()) {
        return Err(invalid(
            "url holds a space or a control character".to_owned(),
        ));
    }
    Ok(())
}

fn check_data(data: &Value) -> Result<(), MetaRefusal> {
    if !data.is_object() {
        return Err(invalid("data must be a JSON object".to_owned()));
    }
    let text = serde_json::to_string(data).map_err(|e| invalid(format!("data: {e}")))?;
    if units(&text) > DATA_MAX {
        return Err(invalid(format!(
            "data must be at most {DATA_MAX} characters as JSON, it is {}",
            units(&text)
        )));
    }
    Ok(())
}

fn check_actions(actions: &[MetaAction]) -> Result<(), MetaRefusal> {
    if actions.len() > ACTIONS_MAX {
        return Err(invalid(format!(
            "an item has at most {ACTIONS_MAX} actions"
        )));
    }
    for (i, action) in actions.iter().enumerate() {
        slug("action id", &action.id, ACTION_ID_MAX)?;
        visible("action label", &action.label, ACTION_LABEL_MAX)?;
        visible("action command", &action.command, COMMAND_MAX)?;
        if actions[..i].iter().any(|a| a.id == action.id) {
            return Err(invalid(format!("two actions have the id {:?}", action.id)));
        }
    }
    Ok(())
}

impl MetaInput {
    /// Reads the `item` of a request's params.
    pub fn parse(item: &Value) -> Result<Self, MetaRefusal> {
        serde_json::from_value(item.clone())
            .map_err(|e| invalid(format!("{SET}: invalid item: {e}")))
    }

    /// The item `plugin` attaches: checked against every limit, owned by `plugin`.
    pub fn into_item(self, plugin: &PluginId) -> Result<MetaItem, MetaRefusal> {
        visible("key", &self.key, KEY_MAX)?;
        visible("kind", &self.kind, KIND_MAX)?;
        visible("label", &self.label, LABEL_MAX)?;
        if let Some(state) = &self.state {
            slug("state", state, STATE_MAX)?;
        }
        if let Some(url) = &self.url {
            check_url(url)?;
        }
        if let Some(title) = &self.title {
            visible("title", title, TITLE_MAX)?;
        }
        if let Some(data) = &self.data {
            check_data(data)?;
        }
        check_actions(&self.actions)?;
        Ok(MetaItem {
            plugin: plugin.clone(),
            key: self.key,
            kind: self.kind,
            label: self.label,
            state: self.state,
            url: self.url,
            title: self.title,
            data: self.data,
            actions: self.actions,
        })
    }
}

/// The params of [`SET`]: the item and the conversation it is for, when not the one calling.
#[derive(Debug, Clone, PartialEq)]
pub struct SetParams {
    /// The item, not yet checked.
    pub item: MetaInput,
    /// A conversation the plugin already attached an item to; `None`: the one calling.
    pub conversation: Option<ConversationId>,
}

/// The params of [`REMOVE`].
#[derive(Debug, Clone, PartialEq)]
pub struct RemoveParams {
    /// The key of the plugin's item.
    pub key: String,
    /// As [`SetParams::conversation`].
    pub conversation: Option<ConversationId>,
}

/// The params of [`LIST`]: both filters are optional.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ListParams {
    /// Only items of this kind.
    #[serde(default)]
    pub kind: Option<String>,
    /// Only items in this state.
    #[serde(default)]
    pub state: Option<String>,
}

fn object<'a>(
    method: &str,
    params: &'a Value,
    keys: &[&str],
) -> Result<&'a serde_json::Map<String, Value>, MetaRefusal> {
    let map = params
        .as_object()
        .ok_or_else(|| invalid(format!("{method}: params must be an object")))?;
    match map.keys().find(|k| !keys.contains(&k.as_str())) {
        Some(extra) => Err(invalid(format!("{method}: unknown param {extra:?}"))),
        None => Ok(map),
    }
}

fn conversation_of(
    method: &str,
    map: &serde_json::Map<String, Value>,
) -> Result<Option<ConversationId>, MetaRefusal> {
    match map.get("conversation") {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(id)) => ConversationId::parse(id)
            .map(Some)
            .map_err(|_| invalid(format!("{method}: `conversation` is not a conversation id"))),
        Some(_) => Err(invalid(format!(
            "{method}: `conversation` must be a string"
        ))),
    }
}

impl SetParams {
    /// Reads [`SET`]'s params.
    pub fn parse(params: &Value) -> Result<Self, MetaRefusal> {
        let map = object(SET, params, &["item", "conversation"])?;
        let item = map
            .get("item")
            .ok_or_else(|| invalid(format!("{SET}: `item` is required")))?;
        Ok(Self {
            item: MetaInput::parse(item)?,
            conversation: conversation_of(SET, map)?,
        })
    }
}

impl RemoveParams {
    /// Reads [`REMOVE`]'s params.
    pub fn parse(params: &Value) -> Result<Self, MetaRefusal> {
        let map = object(REMOVE, params, &["key", "conversation"])?;
        let key = map
            .get("key")
            .and_then(Value::as_str)
            .ok_or_else(|| invalid(format!("{REMOVE}: `key` must be a string")))?;
        Ok(Self {
            key: key.to_owned(),
            conversation: conversation_of(REMOVE, map)?,
        })
    }
}

impl ListParams {
    /// Reads [`LIST`]'s params (`null` is no filter).
    pub fn parse(params: &Value) -> Result<Self, MetaRefusal> {
        if params.is_null() {
            return Ok(Self::default());
        }
        serde_json::from_value(params.clone())
            .map_err(|e| invalid(format!("{LIST}: invalid params: {e}")))
    }
}

/// One change of a conversation's items, made by a plugin.
#[derive(Debug, Clone, PartialEq)]
pub enum MetaChange {
    /// Sets an item, replacing the one with its key.
    Set(MetaItem),
    /// Removes the plugin's item with this key; one not there is ignored.
    Remove(String),
}

/// Whether `plugin` has an item in `items`.
pub fn owns(items: &[MetaItem], plugin: &PluginId) -> bool {
    items.iter().any(|i| &i.plugin == plugin)
}

/// `items` after `change` by `plugin`: a set replaces the item of its key in place or goes last;
/// it is refused with [`MetaRefusal::Full`] when it would pass a cap. Whether anything changed is
/// for the caller to see by comparing.
pub fn changed_by(
    items: &[MetaItem],
    plugin: &PluginId,
    change: &MetaChange,
) -> Result<Vec<MetaItem>, MetaRefusal> {
    let mut after = items.to_vec();
    match change {
        MetaChange::Remove(key) => after.retain(|i| !(&i.plugin == plugin && &i.key == key)),
        MetaChange::Set(item) => {
            if &item.plugin != plugin {
                return Err(invalid(
                    "an item is set by the plugin that owns it".to_owned(),
                ));
            }
            match after
                .iter_mut()
                .find(|i| &i.plugin == plugin && i.key == item.key)
            {
                Some(slot) => *slot = item.clone(),
                None => {
                    if after.len() >= ITEMS_MAX {
                        return Err(MetaRefusal::Full {
                            max: ITEMS_MAX,
                            what: "items",
                        });
                    }
                    if after.iter().filter(|i| &i.plugin == plugin).count() >= ITEMS_PER_PLUGIN_MAX
                    {
                        return Err(MetaRefusal::Full {
                            max: ITEMS_PER_PLUGIN_MAX,
                            what: "items of this plugin",
                        });
                    }
                    after.push(item.clone());
                }
            }
        }
    }
    Ok(after)
}

/// An item of the plugin's, with the conversation it is on: what [`LIST`] answers.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ListedItem {
    /// The conversation carrying it.
    pub conversation: ConversationId,
    /// The item.
    pub item: MetaItem,
}

#[cfg(test)]
#[path = "conversation_meta_tests.rs"]
mod tests;
