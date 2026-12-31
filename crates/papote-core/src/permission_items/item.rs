//! The item: a **kind** and a **target**, written `kind:target` (wiki: Permissions and approval
//! levels › 1. Items). Parsing normalises (see [`super::target`]), so two spellings of one thing
//! are equal items, and an item that exists is always valid.

use super::target;
use crate::plugin::permissions::HostOs;
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use std::fmt;
use std::str::FromStr;

/// Why a text is not an item: names the text and the rule it broke.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("{0}")]
pub struct ItemError(pub(super) String);

/// What an item is about. The list is closed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Kind {
    /// A program a command may run: `program:cargo`.
    #[serde(rename = "program")]
    Program,
    /// Reading files in a folder.
    #[serde(rename = "files.read")]
    FilesRead,
    /// Writing files in a folder.
    #[serde(rename = "files.write")]
    FilesWrite,
    /// Keeping cache files in a folder.
    #[serde(rename = "files.cache")]
    FilesCache,
    /// Connecting to an origin.
    #[serde(rename = "network")]
    Network,
    /// Opening pages of an origin.
    #[serde(rename = "page")]
    Page,
    /// Showing an origin in a frame.
    #[serde(rename = "embed")]
    Embed,
    /// Using one of the person's secrets. Takes no glob.
    #[serde(rename = "secret")]
    Secret,
    /// Using one of the person's connected accounts (design: Connected accounts › 5.2):
    /// `account:<provider>/<key>`, one account, granted with the scopes the plugin declared;
    /// `account:<provider>` is the request a manifest writes, resolved to one account on the
    /// card. A grant also lets the plugin's requests that carry the account's reference reach
    /// the provider's API hosts, and those alone. A glob only restricts: Blocked lists and
    /// size rows (`account:google/*`), never a grant or an act.
    #[serde(rename = "account")]
    Account,
    /// A host capability (`terminal`, `run`…). Takes no glob.
    #[serde(rename = "capability")]
    Capability,
    /// Calling a plugin's tool.
    #[serde(rename = "tool")]
    Tool,
    /// Adding a tool to a conversation: `tool.add:<plugin>.<tool>`, at the size of
    /// `tool:<plugin>.<tool>` (wiki: Permissions and approval levels › 11).
    #[serde(rename = "tool.add")]
    ToolAdd,
    /// Calling another agent (`handoff:<agent>`, `nested:<agent>` or `start:<agent>`).
    #[serde(rename = "agent.call")]
    AgentCall,
    /// Changing a setting.
    #[serde(rename = "settings.change")]
    SettingsChange,
    /// Adding a plugin to the workspace.
    #[serde(rename = "plugin.add")]
    PluginAdd,
    /// Adding one item to a plugin's Granted list: `plugin.grant:<plugin>:<item>`.
    #[serde(rename = "plugin.grant")]
    PluginGrant,
    /// Deleting a workspace.
    #[serde(rename = "workspace.delete")]
    WorkspaceDelete,
    /// An act on a conversation the calling one started, directly or through ones it started
    /// (its child): `conversation.child:<act>`, the act being `start`, `send`, `stop`, `close`
    /// or `wait`. Acts on any other conversation are judged by the tools' own rows.
    #[serde(rename = "conversation.child")]
    ConversationChild,
}

impl Kind {
    /// Every kind, in the order of the wiki's table.
    pub const ALL: [Kind; 18] = [
        Kind::Program,
        Kind::FilesRead,
        Kind::FilesWrite,
        Kind::FilesCache,
        Kind::Network,
        Kind::Page,
        Kind::Embed,
        Kind::Secret,
        Kind::Account,
        Kind::Capability,
        Kind::Tool,
        Kind::ToolAdd,
        Kind::AgentCall,
        Kind::SettingsChange,
        Kind::PluginAdd,
        Kind::PluginGrant,
        Kind::WorkspaceDelete,
        Kind::ConversationChild,
    ];

    /// The kind as written before the colon.
    pub fn as_str(self) -> &'static str {
        match self {
            Kind::Program => "program",
            Kind::FilesRead => "files.read",
            Kind::FilesWrite => "files.write",
            Kind::FilesCache => "files.cache",
            Kind::Network => "network",
            Kind::Page => "page",
            Kind::Embed => "embed",
            Kind::Secret => "secret",
            Kind::Account => "account",
            Kind::Capability => "capability",
            Kind::Tool => "tool",
            Kind::ToolAdd => "tool.add",
            Kind::AgentCall => "agent.call",
            Kind::SettingsChange => "settings.change",
            Kind::PluginAdd => "plugin.add",
            Kind::PluginGrant => "plugin.grant",
            Kind::WorkspaceDelete => "workspace.delete",
            Kind::ConversationChild => "conversation.child",
        }
    }

    /// The kind written `name`, or `None`.
    pub fn from_name(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|k| k.as_str() == name)
    }

    /// Whether a target of this kind may be a glob: `secret` and `capability` name one thing.
    pub fn takes_glob(self) -> bool {
        !matches!(self, Kind::Secret | Kind::Capability)
    }

    /// Whether the target is a folder path (`files.read`, `files.write`, `files.cache`).
    pub fn is_files(self) -> bool {
        matches!(self, Kind::FilesRead | Kind::FilesWrite | Kind::FilesCache)
    }
}

impl fmt::Display for Kind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// What a `plugin.grant` item wraps: the plugin (or `papote`, or a glob) and the item given to
/// it; `inner` is `None` for "any item".
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub(super) struct Wrapped {
    pub(super) plugin: String,
    pub(super) inner: Option<Box<Item>>,
}

/// A permission item: `kind:target`, normalised. The target is one value or a glob.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Item {
    kind: Kind,
    target: String,
    wrapped: Option<Wrapped>,
}

impl Item {
    /// Reads `kind:target` as the OS this build runs on does.
    ///
    /// # Errors
    /// [`ItemError`] naming the text and the rule it breaks.
    pub fn parse(text: &str) -> Result<Self, ItemError> {
        Self::parse_for(text, HostOs::current())
    }

    /// Reads `kind:target` as this OS does, else as the other ([`HostOs::other`]): a manifest
    /// is written once for both, so a path in it may be the other's. Such an item is kept, and
    /// never matches here.
    ///
    /// # Errors
    /// This OS's [`ItemError`] when neither reads it.
    pub(super) fn parse_either_os(text: &str) -> Result<Self, ItemError> {
        let os = HostOs::current();
        Self::parse_for(text, os)
            .or_else(|first| Self::parse_for(text, os.other()).map_err(|_| first))
    }

    /// Reads `kind:target`, normalising for `os` (a program name and a path are lower case on
    /// Windows).
    ///
    /// # Errors
    /// [`ItemError`] for an unknown kind, an empty or malformed target, a glob where the kind
    /// takes none, a category or class as a target, `..` in a file root, and whatever else the
    /// wiki's table does not allow.
    pub fn parse_for(text: &str, os: HostOs) -> Result<Self, ItemError> {
        let (name, target) = text
            .split_once(':')
            .ok_or_else(|| ItemError(format!("{text:?} is not an item: write it `kind:target`")))?;
        let kind = Kind::from_name(name).ok_or_else(|| {
            let kinds: Vec<&str> = Kind::ALL.iter().map(|k| k.as_str()).collect();
            ItemError(format!(
                "unknown kind {name:?} in {text:?}; the kinds are {}",
                kinds.join(", ")
            ))
        })?;
        Self::with_kind(kind, target, os)
    }

    /// An item of `kind` from its `target` alone, normalised for `os`.
    ///
    /// # Errors
    /// As [`Item::parse_for`].
    pub fn with_kind(kind: Kind, target: &str, os: HostOs) -> Result<Self, ItemError> {
        let (target, wrapped) = target::normalise(kind, target, os)?;
        Ok(Self {
            kind,
            target,
            wrapped,
        })
    }

    /// `<kind>:*`, built without parsing so it cannot fail: for the locked rows, which must never
    /// go missing. Only for a kind that takes a glob.
    pub(super) fn any_of(kind: Kind) -> Self {
        debug_assert!(kind.takes_glob(), "{kind} takes no glob");
        Self {
            kind,
            target: "*".to_owned(),
            wrapped: (kind == Kind::PluginGrant).then(|| Wrapped {
                plugin: "*".to_owned(),
                inner: None,
            }),
        }
    }

    /// The item `plugin.grant:<plugin>:<inner>`: adding `inner` to `plugin`'s Granted list
    /// (`plugin` is a plugin id, `papote`, or a glob).
    ///
    /// # Errors
    /// [`ItemError`] when `plugin` is not an id, or `inner` is itself a `plugin.grant`.
    pub fn grant(plugin: &str, inner: &Item) -> Result<Self, ItemError> {
        let (target, wrapped) = target::grant_of(plugin, Some(inner))?;
        Ok(Self {
            kind: Kind::PluginGrant,
            target,
            wrapped: Some(wrapped),
        })
    }

    /// The item's kind.
    pub fn kind(&self) -> Kind {
        self.kind
    }

    /// The normalised target, as written after the first colon.
    pub fn target(&self) -> &str {
        &self.target
    }

    /// For `secret:<plugin>/<id>`: the id, whole (one helper, so every reader of a secret item
    /// agrees on it). `None` for another kind or another plugin's secret.
    pub fn secret_id(&self, plugin: &str) -> Option<&str> {
        (self.kind == Kind::Secret)
            .then(|| self.target.strip_prefix(plugin)?.strip_prefix('/'))
            .flatten()
    }

    /// For an `account` item: the provider (or `*`) and the account key (a value or a glob),
    /// `None` for the request form `account:<provider>`. `None` for another kind.
    pub fn account_parts(&self) -> Option<(&str, Option<&str>)> {
        (self.kind == Kind::Account).then(|| match self.target.split_once('/') {
            Some((provider, key)) => (provider, Some(key)),
            None => (self.target.as_str(), None),
        })
    }

    /// Whether this is the request form `account:<provider>` (or `account:*`), which names no
    /// account: what a manifest and `papote.request_permission` write, resolved to one account
    /// before it is granted. Never in a Granted list, never an act.
    pub fn is_account_request(&self) -> bool {
        matches!(self.account_parts(), Some((_, None)))
    }

    /// Whether the target is a glob (contains `*`). An act is never one.
    pub fn is_glob(&self) -> bool {
        self.target.contains('*')
    }

    /// For a `plugin.grant`: the plugin (an id, `papote` or a glob) and the item given to it,
    /// `None` for "any item". `None` for any other kind.
    pub fn grant_parts(&self) -> Option<(&str, Option<&Item>)> {
        self.wrapped
            .as_ref()
            .map(|w| (w.plugin.as_str(), w.inner.as_deref()))
    }

    pub(super) fn wrapped(&self) -> Option<&Wrapped> {
        self.wrapped.as_ref()
    }
}

impl fmt::Display for Item {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}:{}", self.kind, self.target)
    }
}

impl FromStr for Item {
    type Err = ItemError;

    fn from_str(text: &str) -> Result<Self, Self::Err> {
        Self::parse(text)
    }
}

impl Serialize for Item {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.collect_str(self)
    }
}

impl<'de> Deserialize<'de> for Item {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let text = String::deserialize(deserializer)?;
        Self::parse(&text).map_err(serde::de::Error::custom)
    }
}

/// What is checked: an item that is **a value**, never a glob (`program:bash`,
/// `network:https://ghcr.io`). Lists hold [`Item`]s; the act happening now is an `Act`.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize)]
#[serde(transparent)]
pub struct Act(Item);

impl Act {
    /// The act `item`.
    ///
    /// # Errors
    /// [`ItemError`] when `item` is a glob, or an account request that names no account.
    pub fn new(item: Item) -> Result<Self, ItemError> {
        if item.is_glob() {
            return Err(ItemError(format!(
                "{item} is a glob: an act is one value, only a list holds globs"
            )));
        }
        if item.is_account_request() {
            return Err(ItemError(format!(
                "{item} names no account: an act uses one, `account:<provider>/<account>`"
            )));
        }
        Ok(Self(item))
    }

    /// Reads `kind:target` as the OS this build runs on does, and requires a value.
    ///
    /// # Errors
    /// As [`Item::parse`], and [`Act::new`].
    pub fn parse(text: &str) -> Result<Self, ItemError> {
        Self::new(Item::parse(text)?)
    }

    /// Reads `kind:target` for `os`, and requires a value.
    ///
    /// # Errors
    /// As [`Item::parse_for`], and [`Act::new`].
    pub fn parse_for(text: &str, os: HostOs) -> Result<Self, ItemError> {
        Self::new(Item::parse_for(text, os)?)
    }

    /// The act of adding `act` to `plugin`'s Granted list (`plugin.grant:<plugin>:<act>`), what
    /// the approval level judges at step ③.
    ///
    /// # Errors
    /// [`ItemError`] when `plugin` is not a plugin id, or `act` is a `plugin.grant`.
    pub fn grant(plugin: &str, act: &Act) -> Result<Self, ItemError> {
        Self::new(Item::grant(plugin, &act.0)?)
    }

    /// The item.
    pub fn item(&self) -> &Item {
        &self.0
    }
}

impl fmt::Display for Act {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(f)
    }
}

impl AsRef<Item> for Act {
    fn as_ref(&self) -> &Item {
        &self.0
    }
}
