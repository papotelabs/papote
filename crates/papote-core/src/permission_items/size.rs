//! Risk sizes (wiki: Permissions and approval levels › 2): every item has a size, small, medium
//! or large, from one table of rows that Papote ships and the person may edit. A size is a
//! property of the item, never a target.

use super::item::{Item, Kind};
use crate::plugin::large::{classify_program, large_names};
use crate::plugin::permissions::HostOs;
use serde::{Deserialize, Serialize};

/// How much an item gives away.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize, ts_rs::TS,
)]
#[serde(rename_all = "lowercase")]
#[ts(export)]
pub enum Size {
    /// Little to lose.
    Small,
    /// Changes things, or reaches secrets, that can be put back.
    Medium,
    /// Hard to undo, or reaches far beyond what its name says.
    Large,
}

/// The word, as the wire writes it (`small`): the cards and tool results say it.
impl std::fmt::Display for Size {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::Small => "small",
            Self::Medium => "medium",
            Self::Large => "large",
        })
    }
}

impl Size {
    /// The size of an item of `kind` that no row names: the "Otherwise" column of the wiki's
    /// table. A `plugin.grant` takes the size of what it wraps, so its own is the largest.
    pub fn of_kind(kind: Kind) -> Size {
        match kind {
            Kind::Program
            | Kind::Secret
            | Kind::Account
            | Kind::AgentCall
            | Kind::SettingsChange
            | Kind::PluginAdd => Size::Medium,
            Kind::FilesRead
            | Kind::FilesCache
            | Kind::Network
            | Kind::Page
            | Kind::Embed
            | Kind::Tool
            | Kind::ToolAdd
            | Kind::ConversationChild => Size::Small,
            Kind::FilesWrite | Kind::Capability | Kind::PluginGrant | Kind::WorkspaceDelete => {
                Size::Large
            }
        }
    }
}

/// One row of the table: an item (value or glob) and its size.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[ts(export)]
pub struct SizeRow {
    /// What the row sizes.
    #[ts(as = "String")]
    pub item: Item,
    /// Its size.
    pub size: Size,
}

/// The Risk sizes table.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct RiskSizes {
    rows: Vec<SizeRow>,
}

// The programs Papote rates large (shells, interpreters, build tools, container and cluster
// clients, remote access and elevation) are the large list of `plugin::large`, one list for
// the add card and for this table.

/// The core tools Papote sizes (wiki: Permissions and approval levels › 11): a core tool has no
/// declared size and is small unless a row says otherwise. Listing the workspace's
/// conversations is small, said here so the table shows it: it reads titles, tags and dates,
/// never a message. Reading other conversations is medium; the tools that change settings,
/// plugins, links or workspaces, and the one that sends a message into another conversation,
/// are large, so adding one to a conversation asks on every level that asks at all (the locked
/// row `tool.add:*` · large). Creating or opening a workspace is medium: it changes no other
/// workspace (deleting one is large). Reading a plugin source again is small: under the sandbox it
/// reaches nothing its grant does not hold, and a source whose plugin has a native backend is
/// large whatever the table says (`engine::core_gate`). `papote.tag` and `papote.rename` have no row: small, since they
/// change the calling conversation and the ones it started, and a tag or a title is a label the
/// person sees on the list and changes again in one click. Changing the title or the tags of any
/// other conversation is a permission of its own, `papote.edit_conversation`, medium. So is
/// changing its state (`papote.set_conversation_state`, medium: the person reopens it in one
/// click), and so is deleting it (`papote.delete_conversation`, large: its messages go with it
/// once the undo window has passed). What an agent does to a conversation it started (its child)
/// is judged apart, by the `conversation.child:<act>` rows (start, send, stop, close, wait),
/// small: the tool rows judge the acts on any other conversation.
///
/// These sizes also stand when no row of the person's table covers the tool
/// ([`core_tool_size`]): a table saved before a tool shipped has no row for it, and must not
/// leave a tool that changes settings small.
///
/// The workspace's prepared conversations: listing them is small (it changes nothing);
/// changing them is medium, as a setting of the workspace (a call is judged as
/// `settings.change:preparedConversations`); deleting them is large, since an own preset goes
/// for good.
const CORE_TOOL_SIZES: [(&str, Size); 25] = [
    ("list_conversations", Size::Small),
    ("read_conversation", Size::Medium),
    // The feed holds what plugins reached, what agents called and asked, and what the person
    // did, so reading it is a permission of its own, as reading a conversation is.
    ("read_activity", Size::Medium),
    ("edit_conversation", Size::Medium),
    ("set_conversation_state", Size::Medium),
    ("delete_conversation", Size::Large),
    // Control of a conversation the caller started: waiting reads, stopping and closing change
    // it. A call is judged by the act `conversation.child:<wait|stop|close>`; the size here is
    // what adding the tool to a conversation asks at.
    ("wait_conversation", Size::Small),
    ("stop_conversation", Size::Medium),
    ("close_conversation", Size::Medium),
    ("send_message", Size::Large),
    ("set_settings", Size::Large),
    ("set_agent_defaults", Size::Large),
    ("set_conversation_level", Size::Large),
    ("set_global_settings", Size::Large),
    ("set_security_settings", Size::Large),
    ("propose_plugin", Size::Large),
    ("add_plugin_source", Size::Large),
    // Reading a source again under the sandbox changes nothing its grant does not hold; a
    // source whose plugin has a native backend is large whatever this row says (the core gate).
    ("reload_plugin_source", Size::Small),
    ("request_permission", Size::Large),
    ("link_mcp", Size::Large),
    // Creating or opening a workspace changes no file of another one: Home's first move, which
    // runs with no card where medium acts go through.
    ("create_workspace", Size::Medium),
    ("delete_workspace", Size::Large),
    ("list_prepared", Size::Small),
    ("set_prepared", Size::Medium),
    ("delete_prepared", Size::Large),
];

/// The settings whose change is large whatever the table says: the security settings an agent
/// changes with `papote.set_security_settings` (the approval levels with Always deny, this
/// table, the secrets), each the target of a `settings.change` act. No row makes one smaller,
/// so a level's rule on large acts always reaches them, and an agent cannot shrink the size of
/// the act that changes the sizes. `approvalLevels` is also the act of moving a conversation,
/// an agent's default or the workspace's general default to another level
/// ([`crate::level_change::LEVEL_ACT`]).
pub const ALWAYS_LARGE_SETTINGS: [&str; 3] = ["approvalLevels", "riskSizes", "secrets"];

impl RiskSizes {
    /// The table Papote ships, read for this build's OS.
    pub fn shipped() -> Self {
        Self::shipped_for(HostOs::current())
    }

    /// The table Papote ships (wiki §2), normalised for `os`.
    pub fn shipped_for(os: HostOs) -> Self {
        let rows = large_names()
            .map(|p| (format!("program:{p}"), Size::Large))
            .chain(
                ["${workspace}/**", "${data}/**", "${cache}/**"]
                    .map(|p| (format!("files.write:{p}"), Size::Medium)),
            )
            .chain(["network:*", "page:*", "embed:*"].map(|i| (i.to_owned(), Size::Large)))
            .chain(
                // Reading the conversations' titles, states and costs is small, as
                // `papote.list_conversations` is: no message is read. Detecting its own
                // provider again is small: the plugin learns nothing and names nothing, the
                // check is Papote's own, and it runs at most once per gap.
                [
                    "clipboard.write",
                    "capture.window",
                    "conversations.read",
                    "provider.detect",
                ]
                .map(|c| (format!("capability:{c}"), Size::Small)),
            )
            .chain(
                CORE_TOOL_SIZES
                    .iter()
                    .map(|(t, s)| (format!("tool:papote.{t}"), *s)),
            )
            // What an agent does to a conversation it started: small, so a level that lets
            // small acts through never asks about its own children (the person raises a row to
            // have it asked).
            .chain(
                super::target::CHILD_ACTS
                    .iter()
                    .map(|act| (format!("conversation.child:{act}"), Size::Small)),
            )
            .filter_map(|(text, size)| {
                Item::parse_for(&text, os)
                    .ok()
                    .map(|item| SizeRow { item, size })
            })
            .collect();
        Self { rows }
    }

    /// A table with no rows: every item has its kind's size.
    pub fn empty() -> Self {
        Self { rows: Vec::new() }
    }

    /// The rows, in the order they were added.
    pub fn rows(&self) -> &[SizeRow] {
        &self.rows
    }

    /// Sets the row for `item`: replaces the row of the same item, or adds one.
    pub fn set(&mut self, item: Item, size: Size) {
        match self.rows.iter_mut().find(|r| r.item == item) {
            Some(row) => row.size = size,
            None => self.rows.push(SizeRow { item, size }),
        }
    }

    /// Removes the row of `item`; whether there was one.
    pub fn remove(&mut self, item: &Item) -> bool {
        let before = self.rows.len();
        self.rows.retain(|r| r.item != *item);
        self.rows.len() != before
    }

    /// The size of `item`, a value or a glob.
    ///
    /// The most specific row that covers it gives the size (a value beats a glob, as in a
    /// plain list), except that a row that is a kind's bare `*` sizes only globs: it is how
    /// the table says "anywhere is large" while one named host stays small. With no such row, a
    /// glob takes the largest size of the rows it covers and at least its kind's size, so
    /// `program:*` is large; a value takes its kind's size. A core tool no row covers takes
    /// Papote's size for it ([`CORE_TOOL_SIZES`]), and a glob of tools at least the sizes of
    /// the core tools it names. A `plugin.grant` takes the size of the item it wraps, and the
    /// largest when it wraps "any item". Changing a security setting
    /// ([`ALWAYS_LARGE_SETTINGS`]) is large whatever the rows say.
    pub fn size_of(&self, item: &Item) -> Size {
        if item.kind() == Kind::PluginGrant {
            return match item.grant_parts() {
                Some((_, Some(inner))) => self.size_of(inner),
                _ => Size::Large,
            };
        }
        if item.kind() == Kind::SettingsChange && ALWAYS_LARGE_SETTINGS.contains(&item.target()) {
            return Size::Large;
        }
        let kind_size = Size::of_kind(item.kind());
        if let Some(size) = self.row_size(item) {
            return size;
        }
        // Adding a tool is as big as calling it.
        if item.kind() == Kind::ToolAdd
            && let Ok(tool) = Item::with_kind(Kind::Tool, item.target(), HostOs::current())
        {
            return self.size_of(&tool);
        }
        if !item.is_glob() {
            return core_tool_size(item)
                .or_else(|| large_program(item))
                .unwrap_or(kind_size);
        }
        let core = core_tools_in(item).map(|tool| self.size_of(&tool));
        self.rows
            .iter()
            .filter(|r| item.covers(&r.item))
            .map(|r| r.size)
            .chain(core)
            .fold(kind_size, Size::max)
    }

    /// The size of `item`, a value whose own source declares `declared`: a plugin tool, sized
    /// by its manifest. A plugin can understate it, so a row of this table that covers it
    /// (the most specific, as in [`RiskSizes::size_of`]) gives the size; `declared` only
    /// stands when no row does (wiki: Permissions and approval levels › 3, Manifest).
    pub fn size_of_declared(&self, item: &Item, declared: Size) -> Size {
        self.row_size(item).unwrap_or(declared)
    }

    /// The size of `item` as a request to add it to a plugin's Granted list, once the plugin
    /// runs or an agent asks for it (a plugin's own runtime request, `papote.request_permission`):
    /// [`RiskSizes::size_of`], but never below large for a program (any program runs as the
    /// person, and the large list cannot name every one that runs code) and for a `network` or
    /// `secret` item the plugin's manifest never declared (`declared` false), so a level that
    /// adds small and medium items at once cannot widen a plugin beyond what the person was shown
    /// when adding it.
    pub fn size_of_grant_request(&self, item: &Item, declared: bool) -> Size {
        let size = self.size_of(item);
        let undeclared = !declared && matches!(item.kind(), Kind::Network | Kind::Secret);
        if item.kind() == Kind::Program || undeclared {
            return size.max(Size::Large);
        }
        size
    }

    /// The size of the `account` item `item` granted with `scopes` (design: Connected
    /// accounts › 5.2): a row of this table that covers it gives it (the person's choice);
    /// otherwise the largest size among the scopes, as the catalogue sizes them (a scope it
    /// does not list, or a provider it does not have, is large), and the kind's size (medium)
    /// when there are none. Any other item: [`RiskSizes::size_of`].
    pub fn size_of_account(&self, item: &Item, scopes: &[String]) -> Size {
        if item.kind() != Kind::Account {
            return self.size_of(item);
        }
        if let Some(size) = self.row_size(item) {
            return size;
        }
        let provider = item.account_parts().map(|(p, _)| p).unwrap_or_default();
        super::account::scopes_size(provider, scopes).unwrap_or(Size::of_kind(Kind::Account))
    }

    /// The size of the most specific row that covers `item`, if any. A kind's bare `*` row
    /// sizes only globs.
    fn row_size(&self, item: &Item) -> Option<Size> {
        self.rows
            .iter()
            .filter(|r| r.item.kind() == item.kind() && r.item.covers(item))
            .filter(|r| item.is_glob() || r.item.target() != "*")
            .max_by_key(|r| (r.item.precision(), r.size))
            .map(|r| r.size)
    }
}

/// Large for a program no row covers whose name is on the large list without its version
/// (`python3.12`, `node22`); `None` for any other item.
fn large_program(item: &Item) -> Option<Size> {
    (item.kind() == Kind::Program && classify_program(item.target()).is_some())
        .then_some(Size::Large)
}

/// Papote's size for `item` when it is a core tool of [`CORE_TOOL_SIZES`]
/// (`tool:papote.set_settings`); `None` for any other item.
fn core_tool_size(item: &Item) -> Option<Size> {
    let name = (item.kind() == Kind::Tool).then(|| item.target().strip_prefix("papote."));
    let name = name.flatten()?;
    let sized = CORE_TOOL_SIZES.iter().find(|(tool, _)| *tool == name);
    sized.map(|(_, size)| *size)
}

/// The dotted names of the core tools Papote sizes ([`CORE_TOOL_SIZES`], `papote.set_settings`):
/// acts whose size no row may give, so whoever asks what a row's change moves must ask them by
/// name, as [`RiskSizes::size_of`] sizes them.
pub(crate) fn sized_core_tools() -> impl Iterator<Item = String> {
    CORE_TOOL_SIZES
        .iter()
        .map(|(name, _)| format!("papote.{name}"))
}

/// The core tools of [`CORE_TOOL_SIZES`] that the glob `item` names, for a `tool` glob.
fn core_tools_in(item: &Item) -> impl Iterator<Item = Item> + '_ {
    let tools = (item.kind() == Kind::Tool).then_some(CORE_TOOL_SIZES.iter());
    tools.into_iter().flatten().filter_map(move |(name, _)| {
        let tool = Item::with_kind(Kind::Tool, &format!("papote.{name}"), HostOs::current());
        tool.ok().filter(|tool| item.covers(tool))
    })
}
