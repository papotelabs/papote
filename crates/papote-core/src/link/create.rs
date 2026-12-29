//! Making a link from a draft the person filled in (wiki: External MCP servers › The settings
//! page's **Add**, Adding from an agent's **Link**): the one function both `mcp.add` and the
//! `link-mcp` card's answer call, so the two keep the same rules.
//!
//! Nothing is saved that was not reached: the draft's server is read first, with the draft's
//! secret through a client of its own, and only then is the secret stored, the link saved with
//! the tools the person ticked, and the link turned on in the workspace asked for.
//!
//! **Except an OAuth link**, which cannot be read before it is signed in, nor signed in before
//! it is saved: its server is not asked (it has no token to send), and it is saved with no
//! tools, its status *needs sign-in*; signing in on its page lists them, off and unapproved.

use super::draft::{DraftClients, LinkDraft, draft_link, read_draft};
use super::field::LinkField;
use super::id::{LinkId, check_enable_link, check_new_link_id};
use super::ports::{LinkError, LinkStore};
use super::record::{Link, LinkAuth, LinkStatus};
use super::secrets::LinkSecrets;
use super::secrets::{set_credential, typed_secret};
use super::tool_list::merge_tools;
use crate::ids::WorkspaceSlug;
use crate::plugin::names::PluginId;
use crate::secret_store::saved;
use crate::time::Clock;
use async_trait::async_trait;
use std::sync::Arc;

/// The plugins a link's id must keep apart from (wiki: External MCP servers › Names).
#[async_trait]
pub trait LinkPlugins: Send + Sync {
    /// The id of every plugin Papote has found, installed or not: a new link may take none.
    fn found(&self) -> Vec<PluginId>;

    /// The plugins added to `workspace`: a link of the same id cannot be on there.
    async fn added(&self, workspace: &WorkspaceSlug) -> Result<Vec<PluginId>, LinkError>;
}

/// What making and changing links reaches.
#[derive(Clone)]
pub struct LinkPorts {
    /// The links' records.
    pub store: Arc<dyn LinkStore>,
    /// Their credentials.
    pub secrets: Arc<dyn LinkSecrets>,
    /// A client per draft, reading only the draft's secret.
    pub drafts: DraftClients,
    /// The plugins found and added, for the id rules.
    pub plugins: Arc<dyn LinkPlugins>,
    /// When the first check ran.
    pub clock: Arc<dyn Clock>,
}

/// A link to make.
#[derive(Debug, Clone, Copy)]
pub struct NewLink<'a> {
    /// The fields and the secret the person typed; on a card, the card's data with the
    /// person's changes, never what the agent sent.
    pub draft: &'a LinkDraft,
    /// The tools the person left on, by the name Papote offers them ([`Link::tools`]'s
    /// `name`). Every tool read is approved, since the person saw them all; only these are on.
    pub tools: &'a [String],
    /// The workspace to turn it on in, if any.
    pub workspace: Option<&'a WorkspaceSlug>,
}

/// Makes the link `new` describes and answers it as saved. In order: the draft's rules
/// ([`draft_link`]: [`LinkError::Invalid`], or [`LinkError::LocalAddress`] for an address to
/// confirm), an id already a link's or a found plugin's ([`LinkError::Invalid`]), a plugin of
/// its id added in the workspace ([`LinkError::Refused`]), a typed credential missing
/// ([`LinkError::Invalid`]); then the server is read ([`LinkError::Failed`],
/// [`LinkError::NeedsSignIn`], except for an OAuth link not signed in yet, saved without tools
/// as *needs sign-in*), a ticked tool it does not list is [`LinkError::Invalid`]; then
/// the secret is stored ([`LinkError::SecretStoreLocked`]), the link saved and turned on. A
/// failure before the save leaves nothing behind. A secret saved but not sure to survive a power
/// cut ([`LinkError::was_saved`]) is no failure: the link is made all the same, the doubt logged.
pub async fn create_link(ports: &LinkPorts, new: NewLink<'_>) -> Result<Link, LinkError> {
    let mut link = draft_link(new.draft)?;
    check_free_id(ports, &link.id).await?;
    if let Some(workspace) = new.workspace {
        let added = ports.plugins.added(workspace).await?;
        check_enable_link(&link.id, added.iter()).map_err(LinkError::Refused)?;
    }
    let secret = new.draft.typed_secret();
    if typed_secret(link.auth).is_some() && secret.is_none() {
        return Err(LinkError::field(
            LinkField::Secret,
            missing_credential(&link),
        ));
    }
    let (client, read) = read_draft(&ports.drafts, ports.secrets.clone(), &mut link, secret).await;
    let _ = client.end_session(&link.id).await;
    match read {
        Ok(reading) => {
            link.tools = merge_tools(&[], reading.listing.tools);
            link.faults = reading.listing.faults;
            link.status = LinkStatus::Connected;
            link.checked_at = Some(ports.clock.now());
        }
        // Signing in needs the link saved, and reading it needs the sign-in: an OAuth link is
        // saved first, with no tools, and lists them once signed in.
        Err(LinkError::NeedsSignIn(reason)) if link.auth == LinkAuth::OAuth => {
            link.status = LinkStatus::NeedsSignIn { reason };
        }
        Err(e) => return Err(e),
    }
    if let Some(unknown) = new
        .tools
        .iter()
        .find(|name| !link.tools.iter().any(|t| &t.name == *name))
    {
        return Err(LinkError::field(
            LinkField::Tools,
            format!("the server does not list the tool {unknown}"),
        ));
    }
    for tool in &mut link.tools {
        tool.approved = true;
        tool.on = new.tools.contains(&tool.name);
    }
    let mut unsure = None;
    if let Some(secret) = secret {
        unsure = saved(set_credential(ports.secrets.as_ref(), &link, secret).await)?;
    }
    if let Err(e) = ports.store.put(link.clone()).await {
        // Best effort: a secret without its link would only be a key nobody reads.
        let _ = ports.secrets.clear_all(&link.id).await;
        return Err(e);
    }
    // The link is made: an error now would have the person (or the card) make it again, and
    // find its id taken. The doubt goes to the log, in constant words: neither the link's id nor
    // the error (which may carry it).
    if unsure.is_some() {
        eprintln!(
            "papote-core: a link was made and its secret saved, but it may not survive a power \
             cut: the secret store's folder could not be flushed to disk"
        );
    }
    if let Some(workspace) = new.workspace {
        ports.store.set_enabled(workspace, &link.id, true).await?;
    }
    Ok(link)
}

/// Refuses an id that already names a link, or a plugin Papote found.
async fn check_free_id(ports: &LinkPorts, id: &LinkId) -> Result<(), LinkError> {
    if ports.store.link(id).await?.is_some() {
        return Err(LinkError::field(
            LinkField::Id,
            format!("invalid id: a link of id {id} already exists"),
        ));
    }
    let found = ports.plugins.found();
    check_new_link_id(id, found.iter()).map_err(|words| LinkError::field(LinkField::Id, words))
}

/// What the person must type for `link`'s kind of authentication.
pub(super) fn missing_credential(link: &Link) -> &'static str {
    match typed_secret(link.auth) {
        Some(super::id::LinkSecret::Header) => "enter the header's value",
        _ => "enter the bearer token",
    }
}

#[cfg(test)]
#[path = "create_tests.rs"]
mod tests;
