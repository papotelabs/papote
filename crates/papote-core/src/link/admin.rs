//! Settings › MCP servers (wiki: External MCP servers › The settings page, Methods): what the
//! `mcp.*` methods do, over the links' ports. The person's page only: an agent proposes a link
//! through its card and changes none.
//!
//! The topic `mcpLinks` follows every change through the store ([`super::view`]'s
//! [`super::view::PublishingLinkStore`], which [`LinkAdmin::new`] expects as `ports.store`):
//! each method that changes a secret also saves the record after it.
//!
//! **Sign in** (`mcp.signIn`, wiki: OAuth 2.1) is [`super::sign_in::SignInDesk`]'s, given
//! with [`LinkAdmin::with_sign_in`]; a link removed, or whose tokens' server or client changed,
//! ends its sign-in and forgets its tokens.

use super::create::{LinkPorts, NewLink, create_link, missing_credential};
use super::draft::{DraftTest, LinkDraft, draft_link, test_draft};
use super::fence::Closed;
use super::field::LinkField;
use super::id::{LinkId, LinkSecret, check_enable_link};
use super::ports::{LinkError, McpClient, OAuthSignIn, SignInSpawn};
use super::record::{Link, LinkAuth, LinkStatus};
use super::registry::LinkRegistry;
use super::secrets::{set_credential, typed_secret};
use super::sign_in::{NOT_NEEDED, SignInDesk, SignInWorld};
use super::view::{McpLinkView, McpLinksSnapshot, links_snapshot, saved_view};
use crate::ids::WorkspaceSlug;
use crate::permission_items::Size;
use crate::secret_store::saved;
use futures_util::future::join_all;
use std::sync::Arc;

/// A change to one tool of a link (`mcp.setTool`): each field left out keeps its value.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ToolChange {
    /// The person's switch.
    pub on: Option<bool>,
    /// Its risk size.
    pub size: Option<Size>,
    /// Approves (or withdraws the approval of) its description and schema as they are now.
    pub approve: Option<bool>,
}

/// The service of the settings page.
pub struct LinkAdmin {
    ports: LinkPorts,
    /// The client every saved link shares: its sessions end here.
    client: Arc<dyn McpClient>,
    registry: Arc<LinkRegistry>,
    /// The OAuth sign-ins; `None` where none can run.
    sign_ins: Option<SignInDesk>,
}

impl LinkAdmin {
    /// The service over `ports` (whose store publishes the topic), the shared `client` and the
    /// `registry` that reads saved links again.
    pub fn new(ports: LinkPorts, client: Arc<dyn McpClient>, registry: Arc<LinkRegistry>) -> Self {
        Self {
            ports,
            client,
            registry,
            sign_ins: None,
        }
    }

    /// The service signing OAuth links in through `oauth`, each wait for the browser run by
    /// `spawn`. Without it, **Sign in** is refused.
    pub fn with_sign_in(mut self, oauth: Arc<dyn OAuthSignIn>, spawn: SignInSpawn) -> Self {
        self.sign_ins = Some(SignInDesk::new(oauth, spawn));
        self
    }

    /// What making a link reaches, for the `link-mcp` card's answer ([`create_link`]).
    pub fn ports(&self) -> &LinkPorts {
        &self.ports
    }

    /// `mcp.list` and the topic's snapshot.
    pub async fn list(&self) -> Result<McpLinksSnapshot, LinkError> {
        links_snapshot(self.ports.store.as_ref(), self.ports.secrets.as_ref()).await
    }

    /// `mcp.test`: connects with `draft`, creates nothing, stores nothing.
    pub async fn test(&self, draft: &LinkDraft) -> Result<DraftTest, LinkError> {
        test_draft(&self.ports.drafts, self.ports.secrets.clone(), draft).await
    }

    /// `mcp.add`: makes the link ([`create_link`]) and answers its view.
    pub async fn add(
        &self,
        draft: &LinkDraft,
        tools: &[String],
        workspace: Option<&WorkspaceSlug>,
    ) -> Result<McpLinkView, LinkError> {
        let new = NewLink {
            draft,
            tools,
            workspace,
        };
        let link = create_link(&self.ports, new).await?;
        self.view(&link.id).await
    }

    /// `mcp.update`: the link `draft.id` takes the draft's fields (its id cannot change).
    /// A new secret replaces the saved one; a changed kind of authentication clears the other
    /// kinds' secrets. A bearer token or header value is not carried to another origin, nor to
    /// another kind: the person types it again; an OAuth link whose URL, kind or client id
    /// changes forgets its tokens and is signed in again. When what a connection depends on
    /// changed, the session ends and the link is read again; its outcome is the view's status.
    /// A secret saved but not sure to survive a power cut changes the link all the same, then
    /// answers [`LinkError::NotDurable`].
    pub async fn update(&self, draft: &LinkDraft) -> Result<McpLinkView, LinkError> {
        let changed = draft_link(draft)?;
        let mut link = self.saved(&changed.id).await?;
        let secret = draft.typed_secret();
        let moved = origin(&link.url) != origin(&changed.url) || link.auth != changed.auth;
        if typed_secret(changed.auth).is_some() && secret.is_none() && moved {
            return Err(LinkError::field(
                LinkField::Secret,
                missing_credential(&changed),
            ));
        }
        // A token is for one resource (the URL) and one client: another of either signs in again.
        let tokens_void = link.auth == LinkAuth::OAuth
            && (moved || link.url != changed.url || link.client_id != changed.client_id);
        let reconnect = moved
            || tokens_void
            || link.url != changed.url
            || link.header_name != changed.header_name
            || link.local_address != changed.local_address
            || secret.is_some();
        // A secret saved but not sure to survive a power cut changes it all the same: the
        // record follows, then the doubt is answered.
        let mut unsure = None;
        if let Some(secret) = secret {
            unsure = saved(set_credential(self.ports.secrets.as_ref(), &changed, secret).await)?;
        }
        if link.auth != changed.auth {
            unsure = unsure.or(saved(self.clear_other_secrets(&changed).await)?);
        }
        if tokens_void {
            let forgot = self.ports.secrets.put(&link.id, LinkSecret::OAuth, None);
            unsure = unsure.or(saved(forgot.await)?);
        }
        link.name = changed.name;
        link.set_url(changed.url);
        link.auth = changed.auth;
        link.header_name = changed.header_name;
        link.client_id = changed.client_id;
        link.local_address = changed.local_address;
        link.call_timeout_seconds = changed.call_timeout_seconds;
        if reconnect {
            self.stop_sign_in(&link.id);
            link.status = LinkStatus::Unchecked;
            let _ = self.client.end_session(&link.id).await;
        }
        let id = link.id.clone();
        self.ports.store.put(link).await?;
        if reconnect {
            self.read_again(&id).await?;
        }
        match unsure {
            Some(e) => Err(e),
            None => self.view(&id).await,
        }
    }

    /// The row's **Test** (`mcp.check`): reads the saved link again; what the server answered
    /// is the view's status. Only a locked store or a failing store is an error.
    pub async fn check(&self, id: &LinkId) -> Result<McpLinkView, LinkError> {
        self.saved(id).await?;
        self.read_again(id).await?;
        self.view(id).await
    }

    /// `mcp.remove`: the link's secrets, its session, its record and its rows everywhere.
    /// A locked store removes nothing, so no secret is left without its link. Secrets removed
    /// but not sure to stay removed after a power cut ([`LinkError::was_saved`]) remove the
    /// rest all the same, then answer that doubt.
    pub async fn remove(&self, id: &LinkId) -> Result<(), LinkError> {
        self.saved(id).await?;
        let unsure = saved(self.ports.secrets.clear_all(id).await)?;
        self.stop_sign_in(id);
        let _ = self.client.end_session(id).await;
        self.ports.store.remove(id).await?;
        unsure.map_or(Ok(()), Err)
    }

    /// `mcp.enable`: on or off in `workspace`. On is refused beside a plugin of the same id
    /// ([`LinkError::Refused`]). Off in the last workspace ends its session.
    pub async fn enable(
        &self,
        workspace: &WorkspaceSlug,
        id: &LinkId,
        on: bool,
    ) -> Result<McpLinkView, LinkError> {
        self.saved(id).await?;
        if on {
            let added = self.ports.plugins.added(workspace).await?;
            check_enable_link(id, added.iter()).map_err(LinkError::Refused)?;
        }
        self.ports.store.set_enabled(workspace, id, on).await?;
        if !on && self.ports.store.on_in(id).await?.is_empty() {
            let _ = self.client.end_session(id).await;
        }
        self.view(id).await
    }

    /// `mcp.setTool`: one tool's switch, size or approval, by the name Papote offers it.
    pub async fn set_tool(
        &self,
        id: &LinkId,
        tool: &str,
        change: ToolChange,
    ) -> Result<McpLinkView, LinkError> {
        let mut link = self.saved(id).await?;
        let found = link
            .tools
            .iter_mut()
            .find(|t| t.name == tool)
            .ok_or_else(|| LinkError::Invalid(format!("the link {id} has no tool {tool}")))?;
        if let Some(on) = change.on {
            found.on = on;
        }
        if let Some(size) = change.size {
            found.size = size;
        }
        if let Some(approve) = change.approve {
            found.approved = approve;
        }
        self.ports.store.put(link).await?;
        self.view(id).await
    }

    /// `mcp.signIn`: starts signing the OAuth link `id` in and answers the address the browser
    /// opens, at once; the browser's coming back is awaited in the background, and its outcome
    /// is the link's status ([`SignInDesk`]). A sign-in of the link already running is
    /// replaced. Refused for a link of another kind ([`LinkError::Invalid`]) and while the
    /// store is locked; a server that asks for no token is read again and answers
    /// [`NOT_NEEDED`] ([`LinkError::Failed`]).
    pub async fn sign_in(&self, id: &LinkId) -> Result<String, LinkError> {
        let link = self.saved(id).await?;
        if link.auth != LinkAuth::OAuth {
            return Err(LinkError::Invalid(format!(
                "the link {id} does not sign in through the browser: its authentication is not \
                 OAuth"
            )));
        }
        // A locked store is said now, before the person goes through the browser for nothing.
        self.ports.secrets.which_set(id).await?;
        let desk = self.sign_ins.as_ref().ok_or_else(|| {
            LinkError::Failed("signing in is not available in this Papote".into())
        })?;
        let world = SignInWorld {
            store: self.ports.store.clone(),
            registry: self.registry.clone(),
            clock: self.ports.clock.clone(),
        };
        match desk.start(&link, world).await? {
            Some(address) => Ok(address),
            None => {
                self.read_again(id).await?;
                Err(LinkError::Failed(NOT_NEEDED.into()))
            }
        }
    }

    /// `mcp.cancelSignIn`: closes `id`'s sign-in, whose status then says it was cancelled. No
    /// sign-in running is no error.
    pub async fn cancel_sign_in(&self, id: &LinkId) -> Result<(), LinkError> {
        self.saved(id).await?;
        if let Some(desk) = &self.sign_ins {
            desk.cancel(id);
        }
        Ok(())
    }

    /// Disconnects every saved link: ends its sign-in, if one runs, and its session, all at
    /// once and best effort. The MCP servers feature was turned off (Settings › Experimental).
    /// Nothing saved changes: the records, their cached tools and status, their secrets and
    /// the workspaces they are on in stay, so turning the feature on again finds them as a
    /// start of Papote does, each connected to again at its first use.
    ///
    /// `closed` is the registry's closing this sweep follows ([`LinkAdmin::close`], which
    /// aborted the refreshes and calls admitted before, so none makes a session again once
    /// they are ended). The sweep runs in the background, so the feature may be on again by
    /// then ([`LinkAdmin::reopen`]): it then ends nothing, and never closes the registry
    /// again, which would leave the feature on with every call refused.
    pub async fn disconnect_all(&self, closed: Closed) -> Result<(), LinkError> {
        if !self.registry.still_closed(closed) {
            return Ok(());
        }
        let links = self.ports.store.links().await?;
        // Reading the links waited: the feature may have been turned on meanwhile.
        if !self.registry.still_closed(closed) {
            return Ok(());
        }
        for link in &links {
            self.stop_sign_in(&link.id);
        }
        join_all(links.iter().map(|l| self.client.end_session(&l.id))).await;
        Ok(())
    }

    /// The MCP servers feature is off: refuses every refresh and call of a saved link and
    /// aborts those running ([`LinkRegistry::close`]). Synchronous, so the server calls it at
    /// the switch, before the sweep it runs in the background ([`LinkAdmin::disconnect_all`]
    /// with the answer).
    pub fn close(&self) -> Closed {
        self.registry.close()
    }

    /// The MCP servers feature is on again: refreshes and calls run again.
    pub fn reopen(&self) {
        self.registry.open();
    }
    /// Ends `id`'s sign-in, if one runs, without a word on the link.
    fn stop_sign_in(&self, id: &LinkId) {
        if let Some(desk) = &self.sign_ins {
            desk.stop(id);
        }
    }

    async fn saved(&self, id: &LinkId) -> Result<Link, LinkError> {
        self.ports
            .store
            .link(id)
            .await?
            .ok_or_else(|| LinkError::NotFound(id.clone()))
    }

    async fn view(&self, id: &LinkId) -> Result<McpLinkView, LinkError> {
        saved_view(self.ports.store.as_ref(), self.ports.secrets.as_ref(), id).await
    }

    /// Reads `id` again through the registry, which saves the outcome as its status.
    async fn read_again(&self, id: &LinkId) -> Result<(), LinkError> {
        match self.registry.refresh(id).await {
            Ok(_)
            | Err(
                LinkError::Failed(_) | LinkError::NeedsSignIn(_) | LinkError::LocalAddress { .. },
            ) => Ok(()),
            Err(other) => Err(other),
        }
    }

    /// Clears the secrets `link`'s kind of authentication does not keep, each of them even
    /// after one saved but unsure, whose doubt is answered at the end.
    async fn clear_other_secrets(&self, link: &Link) -> Result<(), LinkError> {
        let keep = typed_secret(link.auth);
        let mut unsure = None;
        for secret in LinkSecret::ALL {
            if Some(secret) != keep {
                let cleared = self.ports.secrets.put(&link.id, secret, None).await;
                unsure = unsure.or(saved(cleared)?);
            }
        }
        unsure.map_or(Ok(()), Err)
    }
}

/// `url`'s scheme, host and port, compared to tell another server from the same one.
fn origin(url: &str) -> Option<String> {
    url::Url::parse(url)
        .ok()
        .map(|u| u.origin().ascii_serialization())
}

#[cfg(test)]
#[path = "admin_tests.rs"]
mod tests;
