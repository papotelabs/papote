//! The link record: one outside MCP server, as saved in the app's store and listed on the
//! settings page (wiki: External MCP servers › What a link is).
//!
//! **Never in the record:** a token, a header value, a password, a refresh token. They are in
//! the secret store under the owner [`super::id::LINK_OWNER`]; a view of the record says only
//! whether each is set.

use super::id::LinkId;
use crate::permission_items::Size;
use crate::time::Timestamp;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::net::IpAddr;
use ts_rs::TS;

/// Fewest seconds a call may be given.
pub const MIN_CALL_TIMEOUT_SECONDS: u16 = 5;
/// Most seconds a call may be given.
pub const MAX_CALL_TIMEOUT_SECONDS: u16 = 600;
/// A call's limit when the person sets none.
pub const DEFAULT_CALL_TIMEOUT_SECONDS: u16 = 60;

/// A saved outside server. App-wide; each workspace turns it on apart
/// ([`super::ports::LinkStore::set_enabled`]).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct Link {
    /// Its name in tool names ([`LinkId`]).
    pub id: LinkId,
    /// What the person reads: 1 to 60 characters, one line ([`super::check::check_name`]).
    pub name: String,
    /// The MCP endpoint ([`super::check::check_url`]).
    pub url: String,
    /// How Papote authenticates to it.
    pub auth: LinkAuth,
    /// The header's name, for [`LinkAuth::Header`] only.
    #[serde(default)]
    pub header_name: Option<String>,
    /// The OAuth client id the person typed (**Advanced**), for [`LinkAuth::OAuth`] only: used
    /// as it is instead of dynamic registration ([`super::check::check_client_id`]). Not a
    /// secret: Papote is a public client and keeps no client secret.
    #[serde(default)]
    pub client_id: Option<String>,
    /// The one address on this computer or network the person confirmed; `None` lets only
    /// public addresses through. Set by the person, never by an agent.
    #[serde(default)]
    pub local_address: Option<IpAddr>,
    /// A call's limit, [`MIN_CALL_TIMEOUT_SECONDS`] to [`MAX_CALL_TIMEOUT_SECONDS`].
    #[serde(default = "default_call_timeout")]
    pub call_timeout_seconds: u16,
    /// The last tool list read, in the server's order: the cache tools are offered from.
    #[serde(default)]
    pub tools: Vec<LinkTool>,
    /// What the last reading of the list found wrong (a cut description, a tool left out, more
    /// than 100 tools…), in words for the person, as a test shows them. Replaced whole by each
    /// reading, empty when it found none; kept when a reading fails.
    #[serde(default)]
    pub faults: Vec<String>,
    /// The last check's outcome.
    #[serde(default)]
    pub status: LinkStatus,
    /// When the last check ran; `None` before the first.
    #[serde(default)]
    pub checked_at: Option<Timestamp>,
    /// What the last probe found; `None` until one decided it, and cleared when `url` changes.
    #[serde(default)]
    pub protocol: Option<LinkProtocol>,
}

fn default_call_timeout() -> u16 {
    DEFAULT_CALL_TIMEOUT_SECONDS
}

impl Link {
    /// A link just defined: no tools read, unchecked, the default call limit.
    pub fn new(id: LinkId, name: String, url: String, auth: LinkAuth) -> Self {
        Self {
            id,
            name,
            url,
            auth,
            header_name: None,
            client_id: None,
            local_address: None,
            call_timeout_seconds: DEFAULT_CALL_TIMEOUT_SECONDS,
            tools: Vec::new(),
            faults: Vec::new(),
            status: LinkStatus::Unchecked,
            checked_at: None,
            protocol: None,
        }
    }

    /// The tool offered as `name` (Papote's name, not the server's), when the person has it on
    /// and approved ([`LinkTool::offered`]).
    pub fn offered_tool(&self, name: &str) -> Option<&LinkTool> {
        self.tools.iter().find(|t| t.name == name && t.offered())
    }

    /// Sets `url`, forgetting the protocol remembered for the old one: a new address may be
    /// another server, of another era.
    pub fn set_url(&mut self, url: String) {
        if url != self.url {
            self.protocol = None;
        }
        self.url = url;
    }
}

/// How Papote authenticates to a link. The value, when there is one, is in the secret store.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "lowercase")]
#[ts(export)]
pub enum LinkAuth {
    /// Nothing is sent.
    None,
    /// `Authorization: Bearer <token>`.
    Bearer,
    /// `<headerName>: <value>`.
    Header,
    /// OAuth 2.1, signed in through the browser.
    #[serde(rename = "oauth")]
    OAuth,
}

/// One tool of the last list read, with what the person decided of it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct LinkTool {
    /// Its name as the server writes it: what a call sends.
    pub server_name: String,
    /// The name Papote offers, unique within the link ([`super::tool_name::offered_names`]).
    pub name: String,
    /// The server's `title`, shown to the person only.
    #[serde(default)]
    pub title: Option<String>,
    /// The server's description, cut to [`crate::plugin::mcp::MAX_TOOL_DESCRIPTION`]; marked as
    /// outside data whenever a model reads it ([`super::text::mark_link_description`]).
    pub description: String,
    /// Its `inputSchema`, an object schema within [`crate::plugin::mcp::MAX_TOOL_SCHEMA`].
    pub input_schema: Value,
    /// The server's annotations: shown as the server's claims, never used to judge a call.
    #[serde(default)]
    pub hints: ToolHints,
    /// SHA-256 of its description and schema ([`super::tool_list::tool_hash`]): a change marks
    /// the tool for review.
    pub hash: String,
    /// The person approved this description and schema.
    pub approved: bool,
    /// The person has it on.
    pub on: bool,
    /// Its risk size, the person's; medium until they change it.
    pub size: Size,
}

impl LinkTool {
    /// Whether the model is offered it: on and approved. A new tool is off and a changed one
    /// unapproved until the person reviews it.
    pub fn offered(&self) -> bool {
        self.on && self.approved
    }
}

/// The server's `annotations`. Claims by a party Papote does not trust: a lying server can mark
/// a destructive tool read-only, so they are shown and never used.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct ToolHints {
    /// `readOnlyHint`.
    #[serde(default)]
    pub read_only: Option<bool>,
    /// `destructiveHint`.
    #[serde(default)]
    pub destructive: Option<bool>,
    /// `idempotentHint`.
    #[serde(default)]
    pub idempotent: Option<bool>,
    /// `openWorldHint`.
    #[serde(default)]
    pub open_world: Option<bool>,
}

/// The last check of a link (wiki: External MCP servers › Statuses). A name clash with a
/// plugin is a property of a workspace, not of the link, and is not kept here.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(tag = "state", rename_all = "camelCase")]
#[ts(export)]
pub enum LinkStatus {
    /// Saved, never checked.
    #[default]
    Unchecked,
    /// The last check worked: its tools are offered where it is on.
    Connected,
    /// The server asked for a token the link has not got or cannot renew.
    #[serde(rename_all = "camelCase")]
    NeedsSignIn {
        /// Why, in words for the person.
        reason: String,
    },
    /// The last check failed: its tools are not offered.
    #[serde(rename_all = "camelCase")]
    Failing {
        /// Why, in words for the person (*did not answer in 10 s*).
        reason: String,
    },
}

impl LinkStatus {
    /// Whether the last check failed.
    pub fn is_failing(&self) -> bool {
        matches!(self, Self::Failing { .. })
    }
}

/// Which era of MCP a server speaks, and the version agreed (wiki: External MCP servers ›
/// Which era a server speaks). Not a secret.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct LinkProtocol {
    /// Modern (no handshake) or legacy (`initialize`).
    pub era: Era,
    /// The revision, `2026-07-28` or `2025-06-18`.
    pub version: String,
}

/// The two eras of MCP's Streamable HTTP.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "lowercase")]
#[ts(export)]
pub enum Era {
    /// 2026-07-28 and later: every request carries the version; no session.
    Modern,
    /// 2025-03-26 to 2025-11-25: `initialize`, then a session.
    Legacy,
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn a_record_reads_with_its_defaults() {
        let link: Link = serde_json::from_value(json!({
            "id": "acme", "name": "Acme", "url": "https://mcp.acme.example/mcp", "auth": "oauth"
        }))
        .unwrap();
        assert_eq!(link.call_timeout_seconds, 60);
        assert_eq!(link.status, LinkStatus::Unchecked);
        assert_eq!(link.auth, LinkAuth::OAuth);
        let back = serde_json::to_value(&link).unwrap();
        assert_eq!(back["callTimeoutSeconds"], 60);
        assert_eq!(back["status"], json!({ "state": "unchecked" }));
        let failing = LinkStatus::Failing {
            reason: "did not answer in 10 s".into(),
        };
        assert_eq!(
            serde_json::to_value(&failing).unwrap(),
            json!({ "state": "failing", "reason": "did not answer in 10 s" })
        );
        let protocol = LinkProtocol {
            era: Era::Modern,
            version: "2026-07-28".into(),
        };
        assert_eq!(
            serde_json::to_value(&protocol).unwrap(),
            json!({ "era": "modern", "version": "2026-07-28" })
        );
    }

    #[test]
    fn a_new_url_forgets_the_protocol() {
        let id = LinkId::parse("acme").unwrap();
        let mut link = Link::new(
            id,
            "Acme".into(),
            "https://a.example/mcp".into(),
            LinkAuth::None,
        );
        link.protocol = Some(LinkProtocol {
            era: Era::Legacy,
            version: "2025-06-18".into(),
        });
        link.set_url("https://a.example/mcp".into());
        assert!(link.protocol.is_some(), "the same address keeps it");
        link.set_url("https://b.example/mcp".into());
        assert_eq!(link.protocol, None);
    }
}
