//! The ports of the links: [`LinkStore`], the records and where they are on (SQLite in
//! `papote-store-sqlite`), [`McpClient`], the one way to an outside server, and [`OAuthSignIn`],
//! a sign-in through the browser (both `papote-mcp-client`). All are faked in tests
//! ([`super::fake`]). The sign-in's listener and what it hands over are shared by every OAuth
//! sign-in ([`crate::oauth::ports`]), re-exported here.

use super::field::LinkField;
use super::id::LinkId;
use super::record::{Link, LinkProtocol};
use crate::ids::WorkspaceSlug;
use async_trait::async_trait;
use serde_json::Value;
use std::collections::BTreeSet;
use std::net::IpAddr;
use std::time::Duration;

/// Why a link's store or server failed.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum LinkError {
    /// No link has this id.
    #[error("no MCP link {0}")]
    NotFound(LinkId),
    /// The server wants a token the link has not got or cannot renew (a `401`, a failed
    /// refresh, a `403 insufficient_scope`): the link needs signing in again.
    #[error("{0}")]
    NeedsSignIn(String),
    /// The server could not be reached or answered wrongly, in words for the person (*did not
    /// answer in 10 s*, *resolves to a private address*). Never holds a secret.
    #[error("{0}")]
    Failed(String),
    /// The secret store is locked, so the link's secret cannot be read or written. Its words
    /// are the store's own, so the shell offers its usual unlock.
    #[error("{}", crate::secret_store::SecretStoreError::Locked)]
    SecretStoreLocked,
    /// A value the person gave is refused (a credential that cannot be a header), in words that
    /// never quote it.
    #[error("{0}")]
    Invalid(String),
    /// [`LinkError::Invalid`] for a value of one form field, which the shell marks.
    #[error("{words}")]
    InvalidField {
        /// The field refused.
        field: LinkField,
        /// Why, in words that never quote a secret.
        words: String,
    },
    /// The server's address is on this computer or the person's network, and the link does not
    /// name it: only the person may confirm `address` ([`Link::local_address`]), never an
    /// agent. Link-local addresses are never this: they are refused outright.
    #[error("{words}")]
    LocalAddress {
        /// The address to confirm.
        address: IpAddr,
        /// The refusal, in words for the person.
        words: String,
    },
    /// The change is refused as things stand (a plugin of the same id is added in the
    /// workspace), in words that name what is in the way.
    #[error("{0}")]
    Refused(String),
    /// The store failed.
    #[error("store: {0}")]
    Store(String),
    /// The secret store **saved** the change, but it may not survive a power cut
    /// ([`crate::secret_store::SecretStoreError::NotDurable`]), in the store's own words. Unlike
    /// every other variant, it never means "nothing changed": a flow goes on to its end as after
    /// a success, then tells it ([`LinkError::was_saved`]).
    #[error("{0}")]
    NotDurable(String),
}

impl LinkError {
    /// Whether the change this error answers was saved all the same
    /// ([`LinkError::NotDurable`]).
    pub fn was_saved(&self) -> bool {
        matches!(self, Self::NotDurable(_))
    }

    /// A refused value of `field`, in `words`.
    pub fn field(field: LinkField, words: impl Into<String>) -> Self {
        Self::InvalidField {
            field,
            words: words.into(),
        }
    }
}

impl crate::secret_store::MaybeSaved for LinkError {
    fn was_saved(&self) -> bool {
        LinkError::was_saved(self)
    }
}

/// A link turned on in a workspace.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WorkspaceLink {
    /// The link.
    pub link: LinkId,
    /// Its tools (offered names) the person allowed to run without asking in this workspace,
    /// as a plugin's `allowedTools` ([`crate::plugin::added::PluginGrant`]).
    pub allowed_tools: BTreeSet<String>,
}

/// The links' records, app-wide, and the workspaces they are on in. The record holds no secret;
/// a link's rows go with it ([`LinkStore::remove`]), a workspace's with the workspace.
#[async_trait]
pub trait LinkStore: Send + Sync {
    /// Every link, by id.
    async fn links(&self) -> Result<Vec<Link>, LinkError>;

    /// One link; `None` when there is none of this id.
    async fn link(&self, id: &LinkId) -> Result<Option<Link>, LinkError>;

    /// Saves `link`, replacing the one of the same id.
    async fn put(&self, link: Link) -> Result<(), LinkError>;

    /// Removes the link and its rows in every workspace. Removing one that is not there is no
    /// error.
    async fn remove(&self, id: &LinkId) -> Result<(), LinkError>;

    /// The links on in `workspace`, by id.
    async fn enabled(&self, workspace: &WorkspaceSlug) -> Result<Vec<WorkspaceLink>, LinkError>;

    /// The workspaces `link` is on in, by slug: for the settings page's switches, and to end
    /// its session once it is on nowhere.
    async fn on_in(&self, link: &LinkId) -> Result<Vec<WorkspaceSlug>, LinkError>;

    /// Turns `link` on or off in `workspace`. Off forgets its allowed tools there. The clash
    /// with a plugin is the caller's to check first ([`super::id::check_enable_link`]).
    async fn set_enabled(
        &self,
        workspace: &WorkspaceSlug,
        link: &LinkId,
        on: bool,
    ) -> Result<(), LinkError>;

    /// Adds `tool` (offered name) to the tools of `link` that run without asking in
    /// `workspace` (the card's **Always allow**). `NotFound` when the link is not on there.
    async fn allow_tool(
        &self,
        workspace: &WorkspaceSlug,
        link: &LinkId,
        tool: &str,
    ) -> Result<(), LinkError>;

    /// Takes `tools` (offered names) of `link` out of the tools that run without asking, in
    /// every workspace it is on in: their description or schema changed, the server added or
    /// dropped them ([`super::tool_list::lost_allowances`]), so the person's **Always allow**
    /// no longer holds. A name not allowed anywhere, or a link on nowhere, is no error.
    async fn disallow_tools(&self, link: &LinkId, tools: &[String]) -> Result<(), LinkError>;
}

/// What a probe found: the era and the server's own words, shown to the person only.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Probe {
    /// The era and version agreed, remembered on the link.
    pub protocol: LinkProtocol,
    /// The server's `serverInfo.name`.
    pub server_name: Option<String>,
    /// The server's `instructions`: never sent to a model.
    pub instructions: Option<String>,
}

/// What the client learnt of a link's server on its own, between the requests the registry
/// made: it is handed over once ([`McpClient::take_news`]) and then forgotten.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ServerNews {
    /// The era and version a request found when it failed the way the other era would and the
    /// client probed again (or when a new session agreed another version): replaces what the
    /// link remembers. `None` when nothing changed.
    pub protocol: Option<LinkProtocol>,
    /// The server sent `notifications/tools/list_changed`: the list is to be read again at the
    /// next turn's start.
    pub list_changed: bool,
}

impl ServerNews {
    /// Whether there is nothing to tell.
    pub fn is_empty(&self) -> bool {
        self.protocol.is_none() && !self.list_changed
    }
}

/// The one way to an outside server. The adapter speaks Streamable HTTP in both eras, judges
/// every address it connects to against the link's [`Link::local_address`], follows no
/// redirect, reads the link's secret itself, and holds the sizes and times of the spec; the
/// core only reads the JSON results ([`super::tool_list`], [`super::result`]).
///
/// **Cancelling:** dropping a returned future closes the request (and, in the legacy era, sends
/// `notifications/cancelled`), best effort. Nothing is ever repeated by the client on its own
/// after it was sent.
#[async_trait]
pub trait McpClient: Send + Sync {
    /// Finds the era the server speaks (`server/discover`, else `initialize`), whatever `link`
    /// remembers. A timeout, a network error or a `5xx` decides nothing ([`LinkError::Failed`]).
    async fn probe(&self, link: &Link) -> Result<Probe, LinkError>;

    /// One page of `tools/list`, from `cursor`: the raw result, read by
    /// [`super::tool_list::ToolListing::add_page`]. Uses the era `link` remembers.
    async fn list_tools(&self, link: &Link, cursor: Option<&str>) -> Result<Value, LinkError>;

    /// `tools/call` of `tool`, the server's own name, with `input`, within `timeout`: the raw
    /// result, read by [`super::result::link_outcome`].
    async fn call_tool(
        &self,
        link: &Link,
        tool: &str,
        input: &Value,
        timeout: Duration,
    ) -> Result<Value, LinkError>;

    /// What the client learnt of `link`'s server since this was last asked: a protocol found
    /// again by [`McpClient::list_tools`] or [`McpClient::call_tool`], a `list_changed` heard on
    /// a stream. The registry asks after each of those and saves it; the client keeps nothing
    /// of it in a store, so it is the registry's to persist.
    fn take_news(&self, link: &LinkId) -> ServerNews;

    /// Ends `link`'s session (the legacy era's `DELETE`) and forgets its connection: the link
    /// was removed, turned off in its last workspace, or its address changed. Best effort; the
    /// default has no session to end.
    async fn end_session(&self, _link: &LinkId) -> Result<(), LinkError> {
        Ok(())
    }
}

pub use crate::oauth::ports::{
    BoxedFuture, LoopbackListener, SignInCallback, SignInEnd, SignInRedirect, SignInSpawn,
};

/// OAuth sign-in of a link (wiki: External MCP servers › OAuth 2.1): the one-shot loopback
/// listener the browser comes back to ([`LoopbackListener::listen`], shared with every OAuth
/// sign-in), and the flow before and after it. The adapter is `papote-mcp-client`'s; the
/// orchestration (one sign-in per link, cancel, the status words) is
/// [`super::sign_in::SignInDesk`].
#[async_trait]
pub trait OAuthSignIn: LoopbackListener {
    /// Asks `link`'s server, with no token, whether it wants a sign-in, and if it does finds
    /// its authorization server and makes the address the browser opens, back to
    /// `redirect_uri`. The words of an error are for the person ("this server needs a client
    /// id: ask its owner for one").
    async fn begin(&self, link: &Link, redirect_uri: &str) -> Result<SignInBegun, LinkError>;
}

/// What [`OAuthSignIn::begin`] found.
pub enum SignInBegun {
    /// The server answered without a token: there is nothing to sign in to.
    NotNeeded,
    /// The sign-in to finish once the browser comes back.
    Open(Box<dyn SignInSession>),
}

/// One sign-in begun: it holds the PKCE verifier and the `state` (secrets, never shown), in
/// memory only, for as long as the browser takes.
#[async_trait]
pub trait SignInSession: Send + Sync {
    /// The address the person's browser opens.
    fn address(&self) -> &str;

    /// The `state` this sign-in sent, which the callback must bring back: the desk gives it to
    /// the loopback listener ([`SignInRedirect::expect_state`]). `None`: not known, the
    /// listener then takes any callback that carries one.
    fn state(&self) -> Option<&str> {
        None
    }

    /// Checks the callback's `query` (as it came, without the `?`) against this sign-in,
    /// exchanges its code and keeps the tokens in the link's secret. Words for the person,
    /// never quoting the code, the state or a token.
    async fn finish(&self, query: &str) -> Result<(), LinkError>;
}
