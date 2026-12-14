//! What views subscribe to: topics, their snapshots, and the `set`/`append` patches the core
//! publishes as things change. The server numbers patches (`seq`) and sends them; the core only
//! says what changed, through an [`EventSink`].

use crate::agent_default::AgentDefault;
use crate::card::Card;
use crate::conversation::{Conversation, Turn, Workspace};
use crate::ids::{CardId, ConversationId, MessageId, RunId, WorkspaceSlug};
use crate::message::Message;
use crate::plugin::event::PluginEvent;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeMap;
use std::fmt;
use ts_rs::TS;

/// A topic: an entity path, `workspaces`, `conversations`, `workspace/<slug>`,
/// `workspace/<slug>/plugins`, `workspace/<slug>/activity`, `workspace/<slug>/agents`,
/// `conversation/<id>`, `secrets` or `mcpLinks`.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Topic {
    /// Every workspace: the list Home and the workspace switcher show
    /// ([`WorkspacesSnapshot`]).
    Workspaces,
    /// Every conversation's header, of every workspace and outside any: Home's list
    /// ([`ConversationsSnapshot`]).
    Conversations,
    /// A workspace: its settings and its conversations' headers.
    Workspace(WorkspaceSlug),
    /// A workspace's plugins: their state and contributions
    /// ([`crate::plugin::view::PluginsSnapshot`]).
    Plugins(WorkspaceSlug),
    /// What a workspace's plugins reached or were refused, the newest kept
    /// ([`crate::plugin::activity_log::ActivitySnapshot`]).
    Activity(WorkspaceSlug),
    /// A workspace's agents, loaded or not ([`crate::agent_file::AgentsSnapshot`]), set again
    /// whole at `["agents"]` when its files change.
    Agents(WorkspaceSlug),
    /// A conversation: its header, messages and cards.
    Conversation(ConversationId),
    /// The secret store: its state and which secrets hold a value, names only
    /// ([`crate::secret_store::service::SecretsSnapshot`]). Instance-wide.
    Secrets,
    /// The MCP links: every outside server defined, where each is on and which of its secrets
    /// hold a value ([`crate::link::view::McpLinksSnapshot`]), set again whole at `["links"]` on
    /// each change. Instance-wide.
    McpLinks,
}

/// The topic text is not a known entity path.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error(
    "unknown topic {0:?}: expected workspaces, conversations, workspace/<slug>, workspace/<slug>/plugins, \
     workspace/<slug>/activity, workspace/<slug>/agents, conversation/<id>, secrets or mcpLinks"
)]
pub struct InvalidTopic(pub String);

impl Topic {
    /// Reads `workspaces`, `conversations`, `workspace/<slug>`, `workspace/<slug>/plugins`,
    /// `workspace/<slug>/activity`, `workspace/<slug>/agents`, `conversation/<id>`, `secrets` or
    /// `mcpLinks`.
    pub fn parse(text: &str) -> Result<Self, InvalidTopic> {
        let bad = || InvalidTopic(text.to_owned());
        if text == "workspaces" {
            return Ok(Topic::Workspaces);
        }
        if text == "conversations" {
            return Ok(Topic::Conversations);
        }
        if text == "secrets" {
            return Ok(Topic::Secrets);
        }
        if text == "mcpLinks" {
            return Ok(Topic::McpLinks);
        }
        match text.split_once('/') {
            Some(("workspace", rest)) => {
                let slug = |s: &str| WorkspaceSlug::parse(s).map_err(|_| bad());
                if let Some(s) = rest.strip_suffix("/plugins") {
                    Ok(Topic::Plugins(slug(s)?))
                } else if let Some(s) = rest.strip_suffix("/activity") {
                    Ok(Topic::Activity(slug(s)?))
                } else if let Some(s) = rest.strip_suffix("/agents") {
                    Ok(Topic::Agents(slug(s)?))
                } else {
                    Ok(Topic::Workspace(slug(rest)?))
                }
            }
            Some(("conversation", id)) => ConversationId::parse(id)
                .map(Topic::Conversation)
                .map_err(|_| bad()),
            _ => Err(bad()),
        }
    }
}

impl fmt::Display for Topic {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Topic::Workspaces => f.write_str("workspaces"),
            Topic::Conversations => f.write_str("conversations"),
            Topic::Workspace(slug) => write!(f, "workspace/{slug}"),
            Topic::Plugins(slug) => write!(f, "workspace/{slug}/plugins"),
            Topic::Activity(slug) => write!(f, "workspace/{slug}/activity"),
            Topic::Agents(slug) => write!(f, "workspace/{slug}/agents"),
            Topic::Conversation(id) => write!(f, "conversation/{id}"),
            Topic::Secrets => f.write_str("secrets"),
            Topic::McpLinks => f.write_str("mcpLinks"),
        }
    }
}

/// One segment of a patch path: an object key (an id or a field name) or an array index.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(untagged)]
#[ts(export)]
pub enum PathSeg {
    /// Object key.
    Key(String),
    /// Array index.
    Index(u32),
}

impl From<&str> for PathSeg {
    fn from(s: &str) -> Self {
        PathSeg::Key(s.to_owned())
    }
}

impl From<String> for PathSeg {
    fn from(s: String) -> Self {
        PathSeg::Key(s)
    }
}

impl From<usize> for PathSeg {
    fn from(i: usize) -> Self {
        // Paths index message blocks; a message never holds 2^32 blocks.
        PathSeg::Index(u32::try_from(i).unwrap_or(u32::MAX))
    }
}

/// A change to a topic's snapshot, addressed by a path from its root.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(tag = "op", rename_all = "camelCase")]
#[ts(export)]
pub enum PatchOp {
    /// Replace (or create) the value at `path`.
    Set {
        /// From the snapshot's root.
        path: Vec<PathSeg>,
        /// The new value.
        #[ts(type = "unknown")]
        value: Value,
    },
    /// Add streamed text to the string at `path`.
    Append {
        /// From the snapshot's root.
        path: Vec<PathSeg>,
        /// The text to add.
        text: String,
    },
}

/// Builds a path from segments: `path!["messages", id.as_str(), "blocks", 0usize]`.
#[macro_export]
macro_rules! path {
    ($($seg:expr),* $(,)?) => { vec![$($crate::view::PathSeg::from($seg)),*] };
}

impl PatchOp {
    /// A `set` of a serializable value. Serializing the core's own types cannot fail; if it
    /// ever did, the value is `null` and the next snapshot repairs the view.
    pub fn set(path: Vec<PathSeg>, value: &impl Serialize) -> Self {
        PatchOp::Set {
            path,
            value: serde_json::to_value(value).unwrap_or(Value::Null),
        }
    }
}

/// Where the core publishes changes. Must not block: the server queues them.
pub trait EventSink: Send + Sync {
    /// Changes to one topic, in order.
    fn publish(&self, topic: &Topic, ops: Vec<PatchOp>);

    /// A plugin backend's `view.event`, for the connections watching the plugin's workspace
    /// (`workspace/<slug>/plugins`). Not a patch: nothing is stored, numbered or replayed, and
    /// with nobody watching it is lost.
    fn plugin_event(&self, event: PluginEvent);

    /// What a plugin reached or tried to: a network request, a socket, a program run, a
    /// secret, a connection of its program through the proxy. The server's sink
    /// ([`crate::plugin::activity_log::ActivitySink`]) feeds Activity and the
    /// `permission-refused` card's desk from here; usage counts are not built. The default
    /// does nothing (the plugin host logs every activity itself).
    fn plugin_activity(&self, activity: crate::plugin::activity::Activity) {
        let _ = activity;
    }

    /// A link owner's `linksChanged`, checked ([`crate::plugin::links_changed`]), for the
    /// connections watching the plugin's workspace (`workspace/<slug>/plugins`), as the
    /// notification `link.changed`. Not a patch, like [`EventSink::plugin_event`]. The default
    /// drops it.
    fn links_changed(&self, event: crate::plugin::links_changed::LinksChanged) {
        let _ = event;
    }

    /// Something to tell the person that belongs to no conversation (today: a plugin refused
    /// outside any turn). Not a patch: the server sends it as the notification [`NOTICE`] to
    /// the connections watching `workspace/<slug>`; nothing is stored or replayed. The default
    /// drops it.
    fn notice(&self, notice: Notice) {
        let _ = notice;
    }

    /// A turn of a workspace's conversation ended ([`crate::turn_ended`]). Not a patch: the
    /// server sends it as `turn.ended` to the connections watching `workspace/<slug>`. The
    /// default drops it.
    fn turn_ended(&self, ended: crate::turn_ended::TurnEnded) {
        let _ = ended;
    }

    /// A new entry of the person's bell, already saved
    /// ([`crate::notification::Notifications::raise`]). The server sends it as the
    /// notification [`crate::notification::NOTIFICATION`] to **every** connection, whatever
    /// it watches. Not a patch. The default drops it.
    fn notification(&self, notification: crate::notification::Notification) {
        let _ = notification;
    }

    /// Notifications the person marked read, already saved. The server sends it as the
    /// notification [`crate::notification::NOTIFICATIONS_READ`] to every connection, so
    /// every window's bell follows. The default drops it.
    fn notifications_read(&self, read: crate::notification::NotificationsRead) {
        let _ = read;
    }

    /// `needs-you` entries whose card settled, already saved. The server sends it as the
    /// notification [`crate::notification::NOTIFICATIONS_SETTLED`] to every connection, so
    /// every window's bell shows the outcome. The default drops it.
    fn notifications_settled(&self, settled: crate::notification::NotificationsSettled) {
        let _ = settled;
    }
}

/// The server notification that carries a [`Notice`].
pub const NOTICE: &str = "notice";

/// `notice` params: one thing to tell the person in a workspace, shown once, as a toast.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename = "NoticeParams")]
pub struct Notice {
    /// The workspace it is about.
    pub workspace: WorkspaceSlug,
    /// One line: for a refusal, `<plugin> was refused <resource> <target>.`
    pub title: String,
    /// More, when there is any.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub body: Option<String>,
    /// For a refusal outside any turn: what was refused (the shell can link to
    /// `/settings/plugins/plugin/<plugin>`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub refused: Option<crate::plugin::refused::Refusal>,
    /// The secret store is locked and a plugin or a tool needed it: the shell offers
    /// **Unlock**. `false` when absent.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    #[ts(as = "Option<bool>", optional)]
    pub secret_store_locked: bool,
    /// A plugin could not run a granted program that is not where its grant says
    /// ([`crate::plugin::missing_program`]): the shell offers **Detect again**
    /// (`plugin.detectPrograms` for `programMissing.plugin` in `workspace`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub program_missing: Option<crate::plugin::missing_program::MissingProgram>,
}

/// Snapshot of `conversation/<id>`. Messages and cards are keyed by id; ids sort by time.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct ConversationSnapshot {
    /// The header. Patched at `["conversation"]` or `["conversation", field]`.
    pub conversation: Conversation,
    /// Patched at `["messages", id]`, `["messages", id, "blocks", i]` and, while streaming,
    /// `append` at `["messages", id, "blocks", i, "text"]`. A `queued` message leaves with
    /// `null` at `["messages", id]`: taken back (`conversation.unqueue`), or read, then set
    /// again `complete` under a new id where the model read it. A snapshot read from the
    /// store holds no `null`; a client treats it as absent.
    pub messages: BTreeMap<MessageId, Message>,
    /// Patched at `["cards", id]`.
    pub cards: BTreeMap<CardId, Card>,
    /// Its turns, keyed by run id (a message's `turnId`): when each started and ended.
    /// Patched (`set`) at `["turns", id]` with the whole turn each time one is saved.
    #[serde(default)]
    pub turns: BTreeMap<RunId, Turn>,
    /// The person's ratings, keyed by [`crate::feedback::Feedback::key`]: `"conversation"` for
    /// the whole conversation, else the id of the assistant message rated. Patched (`set`) at
    /// `["feedback", key]` with the whole rating each time it is set or edited, and `null`
    /// when it is removed (a snapshot read from the store holds no `null`; a client treats it
    /// as absent).
    #[serde(default)]
    pub feedback: BTreeMap<String, crate::feedback::Feedback>,
}

/// Snapshot of `workspace/<slug>`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct WorkspaceSnapshot {
    /// The workspace and its settings. Patched at `["workspace", "settings"]`,
    /// `["workspace", "folder"]`, `["workspace", "avatar"]` (`settings.set`) and
    /// `["workspace", "name"]` (`workspace.rename`; also `workspace.create`, with the
    /// others, so a copy the server still holds of a deleted workspace's topic follows a new
    /// one of the same slug).
    pub workspace: Workspace,
    /// Conversation headers, patched at `["conversations", id]`; `null` when one leaves
    /// (`conversation.delete`). A snapshot read from the store holds no `null`, but the
    /// server's copy of a watched topic keeps them, so a client treats `null` as absent.
    pub conversations: BTreeMap<ConversationId, Option<Conversation>>,
    /// Each agent's default here (Settings › Agents), by agent name; an agent without one is
    /// absent. Patched at `["agentDefaults", agent]`, `null` when one is cleared.
    #[serde(default)]
    pub agent_defaults: BTreeMap<String, Option<AgentDefault>>,
    /// The workspace's general agent default (Settings › Agents), for every agent; `null`
    /// when none is set. Patched (`set`) at `["generalAgentDefault"]` with the whole default,
    /// or `null` when cleared.
    #[serde(default)]
    pub general_agent_default: Option<AgentDefault>,
    /// What the person set for the prepared-conversation presets here (Settings › Prepared
    /// conversations), by preset id: an own preset whole, a change of a plugin's. Patched at
    /// `["prepared", id]`, `null` when one goes. The merged list is `prepared.list`'s.
    #[serde(default)]
    pub prepared: BTreeMap<crate::presets::PresetId, Option<crate::presets::PresetChange>>,
}

/// Snapshot of `conversations`: every conversation's header, of every workspace and outside
/// any, so Home can list them grouped by `workspace` (`null` first, the shell's choice).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct ConversationsSnapshot {
    /// Conversation headers, patched (`set`) at `["conversations", id]`; a move into a
    /// workspace is such a `set`, with the new `workspace`. `null` when one leaves
    /// (`conversation.delete`); a client treats `null` as absent, as in [`WorkspaceSnapshot`].
    pub conversations: BTreeMap<ConversationId, Option<Conversation>>,
}

/// Snapshot of `workspaces`: every workspace, keyed by slug, so every window's list follows
/// `workspace.create`, `workspace.rename`, `workspace.delete` and `settings.set`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct WorkspacesSnapshot {
    /// Workspaces, patched (`set`) at `["workspaces", slug]` with the whole entry on each
    /// change (the record and the plugins added to it: a plugin added or removed sets it
    /// again); `null` when one is deleted. A snapshot read from the store holds no `null`, but
    /// the server's copy of a watched topic keeps them, so a client treats `null` as absent.
    pub workspaces: BTreeMap<WorkspaceSlug, Option<crate::workspace_entry::WorkspaceEntry>>,
}

/// A patch could not be applied: the path does not lead to a value of the right type.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("cannot apply patch at {0}")]
pub struct PatchError(pub String);

/// Applies one op to a JSON value, as a client does. `set` creates missing object keys and may
/// extend an array by one; `append` needs an existing string.
pub fn apply(root: &mut Value, op: &PatchOp) -> Result<(), PatchError> {
    let (path, last) = match op {
        PatchOp::Set { path, .. } | PatchOp::Append { path, .. } => match path.split_last() {
            Some((last, parents)) => (parents, last),
            None => return Err(PatchError("an empty path".into())),
        },
    };
    let err = || PatchError(format!("{path:?} / {last:?}"));
    let mut node = root;
    for seg in path {
        node = match (seg, node) {
            (PathSeg::Key(k), Value::Object(map)) => map
                .entry(k.clone())
                .or_insert_with(|| Value::Object(Default::default())),
            (PathSeg::Index(i), Value::Array(items)) => {
                items.get_mut(*i as usize).ok_or_else(err)?
            }
            _ => return Err(err()),
        };
    }
    match (op, last, node) {
        (PatchOp::Set { value, .. }, PathSeg::Key(k), Value::Object(map)) => {
            map.insert(k.clone(), value.clone());
        }
        (PatchOp::Set { value, .. }, PathSeg::Index(i), Value::Array(items)) => {
            let i = *i as usize;
            match i.cmp(&items.len()) {
                std::cmp::Ordering::Less => items[i] = value.clone(),
                std::cmp::Ordering::Equal => items.push(value.clone()),
                std::cmp::Ordering::Greater => return Err(err()),
            }
        }
        (PatchOp::Append { text, .. }, last, parent) => {
            let target = match (last, parent) {
                (PathSeg::Key(k), Value::Object(map)) => map.get_mut(k),
                (PathSeg::Index(i), Value::Array(items)) => items.get_mut(*i as usize),
                _ => None,
            };
            match target {
                Some(Value::String(s)) => s.push_str(text),
                _ => return Err(err()),
            }
        }
        _ => return Err(err()),
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn topics_round_trip() {
        let t = Topic::parse("conversation/c_01JD3X9A2K0000000000000000").unwrap();
        assert_eq!(t.to_string(), "conversation/c_01JD3X9A2K0000000000000000");
        assert!(Topic::parse("workspace/dev").is_ok());
        assert_eq!(Topic::parse("conversations").unwrap(), Topic::Conversations);
        assert_eq!(Topic::parse("workspaces").unwrap(), Topic::Workspaces);
        assert_eq!(Topic::parse("mcpLinks").unwrap(), Topic::McpLinks);
        assert_eq!(Topic::McpLinks.to_string(), "mcpLinks");
        assert_eq!(Topic::Workspaces.to_string(), "workspaces");
        assert_eq!(Topic::Conversations.to_string(), "conversations");
        assert!(Topic::parse("conversations/x").is_err());
        let p = Topic::parse("workspace/dev/plugins").unwrap();
        assert_eq!(p, Topic::Plugins(WorkspaceSlug::parse("dev").unwrap()));
        assert_eq!(p.to_string(), "workspace/dev/plugins");
        let a = Topic::parse("workspace/dev/activity").unwrap();
        assert!(matches!(&a, Topic::Activity(slug) if slug.as_str() == "dev"));
        assert_eq!(a.to_string(), "workspace/dev/activity");
        assert!(Topic::parse("workspace/Dev/activity").is_err());
        let g = Topic::parse("workspace/dev/agents").unwrap();
        assert_eq!(g.to_string(), "workspace/dev/agents");
        assert!(Topic::parse("workspace/dev/other").is_err());
        assert!(Topic::parse("conversation/m_01JD3X9A2K0000000000000000").is_err());
        assert!(Topic::parse("files/x").is_err());
    }

    #[test]
    fn set_and_append_follow_the_path() {
        let mut v = json!({ "messages": {} });
        let m = json!({ "blocks": [] });
        apply(&mut v, &PatchOp::set(path!["messages", "m_1"], &m)).unwrap();
        let block = json!({ "type": "text", "text": "Hel" });
        apply(
            &mut v,
            &PatchOp::set(path!["messages", "m_1", "blocks", 0usize], &block),
        )
        .unwrap();
        let append = PatchOp::Append {
            path: path!["messages", "m_1", "blocks", 0usize, "text"],
            text: "lo".into(),
        };
        apply(&mut v, &append).unwrap();
        assert_eq!(v["messages"]["m_1"]["blocks"][0]["text"], "Hello");
    }

    #[test]
    fn append_needs_a_string() {
        let mut v = json!({ "a": 1 });
        let op = PatchOp::Append {
            path: path!["a"],
            text: "x".into(),
        };
        assert!(apply(&mut v, &op).is_err());
        let gap = PatchOp::set(path!["list", 3usize], &1);
        let mut w = json!({ "list": [] });
        assert!(apply(&mut w, &gap).is_err());
    }

    #[test]
    fn ops_serialize_as_the_shell_reads_them() {
        let op = PatchOp::Append {
            path: path!["messages", "m_1", "blocks", 0usize, "text"],
            text: "hi".into(),
        };
        assert_eq!(
            serde_json::to_value(&op).unwrap(),
            json!({ "op": "append", "path": ["messages", "m_1", "blocks", 0, "text"], "text": "hi" })
        );
    }
}
