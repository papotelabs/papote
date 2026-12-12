//! A link as the person fills it in, before it is saved (wiki: External MCP servers › The
//! settings page, Network rules): the [`LinkDraft`] that `mcp.test`, `mcp.add`, `mcp.update`
//! and the `link-mcp` card's answer carry, its checks, and **Test**, which connects with it and
//! creates nothing.
//!
//! **The secret of a draft is used once.** It reaches the client through a [`DraftSecrets`],
//! which answers only that value, for only the draft's id, and writes nothing; the client that
//! reads it is made for the one test ([`DraftClients`]) and dropped after.

use super::check::check_link_field;
use super::field::LinkField;
use super::id::{LinkId, LinkSecret};
use super::local::{LocalAddress, unconfirmed_address};
use super::ports::{LinkError, McpClient};
use super::reading::read_tools;
use super::record::{Link, LinkAuth, LinkProtocol, LinkTool};
use super::secrets::LinkSecrets;
use super::secrets::{check_credential, typed_secret};
use super::tool_list::merge_tools;
use crate::secret_store::SecretText;
use async_trait::async_trait;
use serde::{Deserialize, Serialize};
use std::net::IpAddr;
use std::sync::Arc;
use ts_rs::TS;

/// Makes a client that reads its credentials from the given secrets: one per draft test or
/// creation, so a draft's secret never sits in the client every link shares. The server's
/// makes a `papote_mcp_client::HttpMcpClient`.
pub type DraftClients = Arc<dyn Fn(Arc<dyn LinkSecrets>) -> Arc<dyn McpClient> + Send + Sync>;

/// A link's fields as the person typed them, and its secret, once. Not `Serialize`, so a draft
/// with its secret can never be written: not to a card's stored answer, a log or the store.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, TS)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[ts(export)]
pub struct LinkDraft {
    /// The id its tools are named under ([`LinkId`]).
    pub id: String,
    /// What the person reads.
    pub name: String,
    /// The MCP endpoint.
    pub url: String,
    /// How Papote authenticates.
    pub auth: LinkAuth,
    /// The custom header's name, for `header` only.
    #[serde(default)]
    #[ts(optional)]
    pub header_name: Option<String>,
    /// The OAuth client id the person typed (**Advanced**), for `oauth` only; absent, the
    /// sign-in registers Papote with the server.
    #[serde(default)]
    #[ts(optional)]
    pub client_id: Option<String>,
    /// The one local address the person ticked *Connect to … on this computer or my network*
    /// for. Never set by an agent.
    #[serde(default)]
    #[ts(optional)]
    pub local_address: Option<IpAddr>,
    /// A call's limit in seconds; the default when absent.
    #[serde(default)]
    #[ts(optional)]
    pub call_timeout_seconds: Option<u16>,
    /// The bearer token or the header's value the person typed: used by this request only,
    /// stored only by `mcp.add` and `mcp.update`. Never echoed.
    #[serde(default)]
    #[ts(optional)]
    pub secret: Option<SecretText>,
}

impl LinkDraft {
    /// The secret the person typed, when there is a non-empty one.
    pub fn typed_secret(&self) -> Option<&SecretText> {
        self.secret.as_ref().filter(|s| !s.expose().is_empty())
    }
}

/// What **Test** found.
#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[serde(tag = "outcome", rename_all = "camelCase")]
#[ts(export)]
pub enum DraftTest {
    /// The server answered: its era, its own words for the person, and its tools (named as
    /// Papote would offer them, each off and unapproved until **Add** says otherwise).
    #[serde(rename_all = "camelCase")]
    Connected {
        /// The era and version it speaks.
        protocol: LinkProtocol,
        /// Its `serverInfo.name`.
        server_name: Option<String>,
        /// Its `instructions`: shown to the person, never sent to a model.
        instructions: Option<String>,
        /// Its tools, in its order.
        tools: Vec<LinkTool>,
        /// Why some tools were left out or cut.
        faults: Vec<String>,
    },
    /// The server wants a token the draft has not got (or refused the one given).
    NeedsSignIn {
        /// Why, in words for the person.
        reason: String,
    },
    /// The address is on this computer or the person's network: nothing was sent until the
    /// person confirms it (`localAddress`), then tests again.
    NeedsConfirmation {
        /// The address to confirm.
        local: LocalAddress,
    },
    /// The server could not be reached or answered wrongly.
    Failed {
        /// Why, in words for the person.
        reason: String,
    },
}

/// The link `draft` describes, unchecked and without tools, or why it cannot be one: the id's
/// and fields' rules ([`LinkError::Invalid`]), then an address on this computer or network that
/// `localAddress` does not confirm ([`LinkError::LocalAddress`]), and a secret that cannot be
/// its kind's credential.
pub fn draft_link(draft: &LinkDraft) -> Result<Link, LinkError> {
    let id = LinkId::parse(&draft.id)
        .map_err(|e| LinkError::field(LinkField::Id, format!("invalid id: {e}")))?;
    let mut link = Link::new(id, draft.name.clone(), draft.url.clone(), draft.auth);
    link.header_name = draft.header_name.clone();
    link.client_id = draft.client_id.clone();
    if let Some(seconds) = draft.call_timeout_seconds {
        link.call_timeout_seconds = seconds;
    }
    let unconfirmed = unconfirmed_address(&draft.url, draft.local_address);
    // Every other rule first, as if the address were confirmed, so the confirmation is asked
    // for only a draft that would otherwise be saved.
    link.local_address = unconfirmed.map(|l| l.address).or(draft.local_address);
    check_link_field(&link).map_err(|(field, words)| LinkError::field(field, words))?;
    if let Some(local) = unconfirmed {
        return Err(LinkError::LocalAddress {
            address: local.address,
            words: format!(
                "{} is on this computer or your network: connect to it only once you confirm it",
                local.address
            ),
        });
    }
    link.local_address = draft.local_address;
    if let Some(secret) = draft.typed_secret() {
        check_credential(draft.auth, secret)
            .map_err(|words| LinkError::field(LinkField::Secret, words))?;
    }
    Ok(link)
}

/// **Test**: connects with `draft` and its secret, through a client made by `clients` for this
/// test only, and reads its tools. Creates nothing and stores nothing. A draft whose fields are
/// refused is an error ([`LinkError::Invalid`]); what the server answered is a [`DraftTest`].
pub async fn test_draft(
    clients: &DraftClients,
    stored: Arc<dyn LinkSecrets>,
    draft: &LinkDraft,
) -> Result<DraftTest, LinkError> {
    let mut link = match draft_link(draft) {
        Err(LinkError::LocalAddress { address, words }) => {
            return Ok(match LocalAddress::of(address) {
                Some(local) => DraftTest::NeedsConfirmation { local },
                None => DraftTest::Failed { reason: words },
            });
        }
        other => other?,
    };
    let (client, read) = read_draft(clients, stored, &mut link, draft.typed_secret()).await;
    // A legacy server's session for a test is not left open.
    let _ = client.end_session(&link.id).await;
    let reading = match read {
        Ok(reading) => reading,
        Err(LinkError::NeedsSignIn(reason)) => return Ok(DraftTest::NeedsSignIn { reason }),
        Err(LinkError::Failed(reason)) => return Ok(DraftTest::Failed { reason }),
        Err(LinkError::LocalAddress { address, words }) => {
            return Ok(match LocalAddress::of(address) {
                Some(local) => DraftTest::NeedsConfirmation { local },
                None => DraftTest::Failed { reason: words },
            });
        }
        Err(other) => return Err(other),
    };
    let probe = reading.probe;
    Ok(DraftTest::Connected {
        protocol: link.protocol.clone().ok_or_else(|| {
            LinkError::Failed("the server's protocol could not be decided".into())
        })?,
        server_name: probe.as_ref().and_then(|p| p.server_name.clone()),
        instructions: probe.and_then(|p| p.instructions),
        tools: merge_tools(&[], reading.listing.tools),
        faults: reading.listing.faults,
    })
}

/// Reads `link`'s tools with a client of its own that knows only `secret`: the client is
/// returned so the caller ends its session once done with it.
pub(super) async fn read_draft(
    clients: &DraftClients,
    stored: Arc<dyn LinkSecrets>,
    link: &mut Link,
    secret: Option<&SecretText>,
) -> (
    Arc<dyn McpClient>,
    Result<super::reading::Reading, LinkError>,
) {
    let secrets = DraftSecrets::new(stored, link, secret);
    let client = clients(Arc::new(secrets));
    let read = read_tools(client.as_ref(), link).await;
    (client, read)
}

/// The secrets a draft's client reads: the typed value, for the draft's own id and kind only,
/// and nothing of the store, so a saved token is never sent to an address the person is only
/// trying. Writes nothing. Its values to hide are the store's and the typed one.
pub struct DraftSecrets {
    stored: Arc<dyn LinkSecrets>,
    link: LinkId,
    typed: Option<(LinkSecret, SecretText)>,
}

impl DraftSecrets {
    /// The secrets of `link` (a draft) holding `secret` under its kind's key; `stored` is read
    /// only for the values a server's words are cleaned of.
    pub fn new(stored: Arc<dyn LinkSecrets>, link: &Link, secret: Option<&SecretText>) -> Self {
        let typed = typed_secret(link.auth).zip(secret.cloned());
        Self {
            stored,
            link: link.id.clone(),
            typed,
        }
    }
}

#[async_trait]
impl LinkSecrets for DraftSecrets {
    async fn get(
        &self,
        link: &LinkId,
        secret: LinkSecret,
    ) -> Result<Option<SecretText>, LinkError> {
        Ok(self
            .typed
            .as_ref()
            .filter(|(kind, _)| *link == self.link && *kind == secret)
            .map(|(_, value)| value.clone()))
    }

    async fn put(
        &self,
        _link: &LinkId,
        _secret: LinkSecret,
        _value: Option<&SecretText>,
    ) -> Result<(), LinkError> {
        Err(LinkError::Invalid("a draft keeps no secret".into()))
    }

    async fn which_set(&self, link: &LinkId) -> Result<Vec<LinkSecret>, LinkError> {
        Ok(self
            .typed
            .iter()
            .filter(|_| *link == self.link)
            .map(|(kind, _)| *kind)
            .collect())
    }

    async fn values_to_hide(&self) -> Vec<SecretText> {
        let mut values = self.stored.values_to_hide().await;
        values.extend(self.typed.iter().map(|(_, value)| value.clone()));
        values
    }
}

#[cfg(test)]
#[path = "draft_tests.rs"]
mod tests;
