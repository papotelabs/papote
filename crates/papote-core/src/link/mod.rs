//! MCP links: outside MCP servers whose tools Papote serves as its own, named
//! `<link>.<tool>` (wiki: External MCP servers). The domain only, without IO: the link's id and
//! record, the rules of its fields and names, reading a server's tool list and results, the
//! markers its words are put between, and the [`registry::LinkRegistry`] over two ports,
//! [`ports::LinkStore`] and [`ports::McpClient`], faked in tests (feature `fakes`).
//!
//! The client that speaks HTTP to a server is `papote-mcp-client`; the tables are in
//! `papote-store-sqlite`. Settings › MCP servers is [`admin::LinkAdmin`]; a link is made from a
//! draft by [`create::create_link`], for the page and the `link-mcp` card alike, and signed in
//! by [`sign_in::SignInDesk`]. The engine takes a turn's snapshot from the registry, offers
//! its tools and calls them (`engine/links.rs`, `engine/link_call.rs`).

pub mod admin;
pub mod check;
pub mod create;
pub mod draft;
pub mod fence;
pub mod field;
pub mod id;
pub mod local;
pub mod mcp_header;
pub mod notice;
pub mod oauth;
pub mod ports;
pub mod reading;
pub mod record;
pub mod registry;
pub mod result;
pub mod secrets;
pub mod sign_in;
pub mod snapshot;
pub mod text;
pub mod tool_list;
pub mod tool_name;
pub mod view;

#[cfg(any(test, feature = "fakes"))]
pub mod fake;
#[cfg(any(test, feature = "fakes"))]
pub mod fake_secrets;
#[cfg(any(test, feature = "fakes"))]
pub mod fake_sign_in;
#[cfg(test)]
mod test_world;
#[cfg(test)]
mod unsure_tests;

pub use admin::{LinkAdmin, ToolChange};
pub use create::{LinkPlugins, LinkPorts, NewLink, create_link};
pub use draft::{DraftClients, DraftTest, LinkDraft};
pub use field::LinkField;
pub use id::{LINK_OWNER, LinkId};
pub use notice::{LinkNotice, LinkNoticeKind};
pub use oauth::OAuthTokens;
pub use ports::{
    LinkError, LinkStore, LoopbackListener, McpClient, OAuthSignIn, ServerNews, SignInBegun,
    SignInCallback, SignInEnd, SignInRedirect, SignInSession, SignInSpawn,
};
pub use record::Link;
pub use registry::LinkRegistry;
pub use secrets::{Credential, LinkSecrets};
pub use sign_in::SignInDesk;
