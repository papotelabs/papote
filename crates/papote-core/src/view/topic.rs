//! The topics views subscribe to, as entity paths ([`Topic`]), and how their text reads.

use crate::ids::{ConversationId, WorkspaceSlug};
use std::fmt;

/// A topic: an entity path, `workspaces`, `conversations`, `workspace/<slug>`,
/// `workspace/<slug>/plugins`, `workspace/<slug>/activity`, `workspace/<slug>/agents`,
/// `conversation/<id>`, `secrets`, `mcpLinks`, `accounts` or `background`.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Topic {
    /// Every workspace: the list Home and the workspace switcher show
    /// ([`super::WorkspacesSnapshot`]).
    Workspaces,
    /// Every conversation's header, of every workspace and outside any: Home's list
    /// ([`super::ConversationsSnapshot`]).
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
    /// The connected accounts: the providers, with whether the person's own client is set, and
    /// every account with its status and the plugins granted it, never a token (design:
    /// Connected accounts › 7). Set again whole at `["providers"]` and `["accounts"]` on each
    /// change. Instance-wide.
    Accounts,
    /// The background activities running now, of every workspace and of none: the status
    /// bar's tray ([`crate::background::BackgroundSnapshot`]). Instance-wide.
    Background,
}

/// The topic text is not a known entity path.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error(
    "unknown topic {0:?}: expected workspaces, conversations, workspace/<slug>, workspace/<slug>/plugins, \
     workspace/<slug>/activity, workspace/<slug>/agents, conversation/<id>, secrets, mcpLinks, \
     accounts or background"
)]
pub struct InvalidTopic(pub String);

impl Topic {
    /// Reads `workspaces`, `conversations`, `workspace/<slug>`, `workspace/<slug>/plugins`,
    /// `workspace/<slug>/activity`, `workspace/<slug>/agents`, `conversation/<id>`, `secrets`,
    /// `mcpLinks`, `accounts` or `background`.
    pub fn parse(text: &str) -> Result<Self, InvalidTopic> {
        let bad = || InvalidTopic(text.to_owned());
        match text {
            "workspaces" => return Ok(Topic::Workspaces),
            "conversations" => return Ok(Topic::Conversations),
            "secrets" => return Ok(Topic::Secrets),
            "mcpLinks" => return Ok(Topic::McpLinks),
            "accounts" => return Ok(Topic::Accounts),
            "background" => return Ok(Topic::Background),
            _ => {}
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
            Topic::Accounts => f.write_str("accounts"),
            Topic::Background => f.write_str("background"),
        }
    }
}
