//! MCP links in a turn (wiki: External MCP servers › The tool list, Approval): the turn's
//! snapshot of the links on in its workspace, taken from the registry at the turn's start and
//! frozen for all its steps (so a list that changes mid-turn changes neither the prompt nor
//! what a call reaches), the notices of the links it leaves out, and the gate on a link tool's
//! call.
//!
//! The snapshot is kept in memory per turn and forgotten when the turn is over
//! ([`Engine::forget_links`]); after a restart a turn still running takes a new one. The links
//! the registry hands back to be refreshed go to the server's hook, which reads them without
//! holding the turn: the engine never spawns.
//!
//! All of it is behind the `mcpServers` experimental feature ([`Engine::mcp_servers_on`]):
//! while it is off a turn has no link, so no tool of one is offered and no server is reached.

use super::drive::Run;
use super::gate::{arguments_details, cut};
use super::tools::{ToolStep, unknown};
use super::{Engine, EngineError};
use crate::card::{Card, CardBody};
use crate::confirm::{ACTION_MAX, ConfirmSource, ConfirmWhy, ConfirmationData, fallback};
use crate::ids::{RunId, ToolCallId, WorkspaceSlug};
use crate::link::registry::TurnLinks;
use crate::link::snapshot::{FoundTool, LinkSnapshot};
use crate::link::{Link, LinkId, LinkNotice, LinkPorts, LinkRegistry};
use crate::link_mcp::MCP_SERVERS_OFF;
use crate::notify::{NotificationData, TITLE_MAX};
use crate::permission_items::State;
use crate::store::ChangeSet;
use serde_json::Value;
use std::collections::HashMap;
use std::sync::{Arc, Mutex, MutexGuard};

/// Reads the links a turn's start offered from a cache that is due, without holding the turn:
/// the server spawns [`LinkRegistry::refresh`] of each.
pub type LinkRefreshHook = Arc<dyn Fn(Vec<LinkId>) + Send + Sync>;

/// What the gate's card on a link tool adds under the call's arguments, before any first-use
/// note: where the arguments go.
pub const LINK_GATE_NOTE: &str = "This tool belongs to an outside MCP server: the arguments \
above are sent to it.";

/// What the first-use card of a link tool adds last.
pub const LINK_FIRST_USE_NOTE: &str = "This tool has not run in this workspace yet. **Allow \
once** runs this call; **Always allow** lets this tool run here from now on without asking.";

/// The error result of a call of a link tool held back for the person's review (wiki: External
/// MCP servers › Review before use): the model is told the tool exists and why it cannot run,
/// so it does not retry it under another name.
pub(crate) fn held_back_result(dotted: &str) -> String {
    format!(
        "{dotted} is held back until the person reviews it in Settings › MCP servers: the \
         server added it or changed its description since it was approved"
    )
}

/// The engine's links: none until [`Engine::with_links`].
#[derive(Default)]
pub(super) struct EngineLinks {
    registry: Option<Arc<LinkRegistry>>,
    refresh: Option<LinkRefreshHook>,
    /// What making a link reaches, for the `link-mcp` card ([`Engine::with_link_ports`]).
    ports: Option<LinkPorts>,
    /// Each running turn's snapshot, taken at its first need.
    frozen: Mutex<HashMap<RunId, Arc<LinkSnapshot>>>,
}

impl EngineLinks {
    fn frozen(&self) -> MutexGuard<'_, HashMap<RunId, Arc<LinkSnapshot>>> {
        // A panic while holding it leaves whole snapshots, still usable.
        self.frozen.lock().unwrap_or_else(|p| p.into_inner())
    }
}

/// A link tool's call the gate let through: the link as the turn took it, and the tool as the
/// server names it.
pub(super) struct LinkCall {
    pub link: Link,
    /// What the call sends.
    pub server_name: String,
    /// `<link>.<tool>`, the offered name.
    pub dotted: String,
}

impl LinkCall {
    fn of(found: &FoundTool<'_>, dotted: &str) -> Self {
        Self {
            link: found.link.clone(),
            server_name: found.tool.server_name.clone(),
            dotted: dotted.to_owned(),
        }
    }
}

impl Engine {
    /// Offers the tools of the MCP links on in each workspace, through `registry`; `refresh`
    /// reads again, without holding a turn, the links a turn's start offered from a cache that
    /// is due. Without it no link is offered; nor while the flag source says MCP servers are
    /// off ([`Engine::with_flag_source`]).
    pub fn with_links(mut self, registry: Arc<LinkRegistry>, refresh: LinkRefreshHook) -> Self {
        self.links.registry = Some(registry);
        self.links.refresh = Some(refresh);
        self
    }

    /// Lets an agent propose a link with `papote.link_mcp`: its card's **Link** makes the link
    /// over `ports` ([`crate::link::create_link`], as `mcp.add` does). Without it the tool is
    /// not offered.
    pub fn with_link_ports(mut self, ports: LinkPorts) -> Self {
        self.links.ports = Some(ports);
        self
    }

    /// The ports of [`Engine::with_link_ports`].
    pub(super) fn link_ports(&self) -> Option<&LinkPorts> {
        self.links.ports.as_ref()
    }

    /// The registry of [`Engine::with_links`], for the server's own uses of it.
    pub fn link_registry(&self) -> Option<Arc<LinkRegistry>> {
        self.links.registry.clone()
    }

    /// Whether Settings › Experimental has MCP servers on, read now. While it is off the
    /// engine reads no link, offers none, calls none and makes none: every way to the registry
    /// below goes through [`Engine::live_registry`] (but the store read that tells a link's
    /// card from a plugin's, to refuse it), and a turn's snapshot reads as empty even when it
    /// was taken before the switch was turned off.
    pub(super) fn mcp_servers_on(&self) -> bool {
        self.flag_source.flags().mcp_servers
    }

    /// The registry, while MCP servers are on.
    pub(super) fn live_registry(&self) -> Option<&Arc<LinkRegistry>> {
        self.links
            .registry
            .as_ref()
            .filter(|_| self.mcp_servers_on())
    }

    /// The snapshot `turn` took, if it took one; none while MCP servers are off.
    pub(super) fn frozen_links(&self, turn: &RunId) -> Option<Arc<LinkSnapshot>> {
        if !self.mcp_servers_on() {
            return None;
        }
        self.links.frozen().get(turn).cloned()
    }

    /// Forgets `turn`'s snapshot: the turn is over.
    pub(super) fn forget_links(&self, turn: &RunId) {
        self.links.frozen().remove(turn);
    }

    /// `run`'s snapshot: the one its turn took, else taken now from the registry, with a
    /// notice for each link it leaves out and the due ones handed to be refreshed. Empty
    /// outside a workspace, without links, or while MCP servers are off (nothing is then taken
    /// or kept, so a turn running when they are turned on takes its snapshot at its next
    /// step). A store that fails offers no link this turn.
    pub(super) async fn turn_links(&self, run: &Run) -> Arc<LinkSnapshot> {
        if let Some(frozen) = self.frozen_links(&run.turn.id) {
            return frozen;
        }
        let (Some(registry), Some(ws)) = (self.live_registry(), &run.conv.workspace) else {
            return Arc::default();
        };
        let taken = registry.start_turn(ws).await.unwrap_or_else(|e| {
            eprintln!(
                "papote-core: turn {}: the MCP links were not read: {e}",
                run.turn.id
            );
            TurnLinks::default()
        });
        // Turned off while the links were read: this step offers none, refreshes none and
        // keeps nothing, as if it had started off.
        if !self.mcp_servers_on() {
            return Arc::default();
        }
        if !taken.refresh_later.is_empty()
            && let Some(refresh) = &self.links.refresh
        {
            refresh(taken.refresh_later);
        }
        if let Err(e) = self.tell_link_notices(run, &taken.notices).await {
            eprintln!(
                "papote-core: turn {}: a link's notice was not kept: {e}",
                run.turn.id
            );
        }
        // Another step of the same turn (an outside agent's segment) may have taken one
        // meanwhile: the first stands.
        let snapshot = Arc::new(taken.snapshot);
        let mut frozen = self.links.frozen();
        frozen
            .entry(run.turn.id.clone())
            .or_insert(snapshot)
            .clone()
    }

    /// The links on in `ws` as a turn starting now would take them, for listing a
    /// conversation's tools outside a turn: no notice is told, nothing refreshed, nothing kept.
    /// Empty without links, while MCP servers are off, or when they cannot be read.
    pub(super) async fn links_now(&self, ws: &crate::ids::WorkspaceSlug) -> LinkSnapshot {
        match self.live_registry() {
            Some(registry) => registry
                .current(ws)
                .await
                .map(|t| t.snapshot)
                .unwrap_or_default(),
            None => LinkSnapshot::default(),
        }
    }

    /// The ids of the links of `run`'s turn, for marking a result as an outside server's.
    pub(super) async fn turn_link_ids(&self, run: &Run) -> Vec<LinkId> {
        self.turn_links(run).await.link_ids().cloned().collect()
    }

    /// One `notification` line per notice, waiting for nobody, carrying its link's id; not
    /// repeated while the same words about the same link stand in the conversation.
    async fn tell_link_notices(
        &self,
        run: &Run,
        notices: &[LinkNotice],
    ) -> Result<(), EngineError> {
        if notices.is_empty() {
            return Ok(());
        }
        let before = self.ports.store.cards(&run.conv.id).await?;
        for notice in notices {
            let title = cut(&notice.text, TITLE_MAX);
            let said = before.iter().any(|k| {
                matches!(&k.body, CardBody::Notification(d)
                    if k.tool_call_id.is_none()
                        && d.title == title
                        && d.mcp_link.as_ref() == Some(&notice.link))
            });
            if said {
                continue;
            }
            let data = NotificationData {
                title,
                body: None,
                action: None,
                mcp_link: Some(notice.link.clone()),
            };
            let text = crate::notify::fallback(&data);
            let mut card = self.new_card(&run.turn, None, CardBody::Notification(data), text);
            // A line, not a card the person answers or is told of: no status, no bell.
            card.status = None;
            self.commit(ChangeSet {
                cards: vec![card.clone()],
                ..Default::default()
            })
            .await?;
            self.publish_card(&card);
        }
        Ok(())
    }

    /// The step of a call `name` whose first part is a link of the turn's snapshot: run, or
    /// held first on the gate's card, refused with a notice when the tool is held back for the
    /// person's review, or `unknown tool` when the link does not offer that tool.
    /// `None` when the name is not a link's.
    pub(super) async fn link_call_step(
        &self,
        run: &Run,
        id: &ToolCallId,
        name: &str,
        input: &Value,
    ) -> Option<ToolStep> {
        let (link, tool) = name.split_once('.')?;
        let links = self.turn_links(run).await;
        if !links.has_link(link) {
            return None;
        }
        let Some(found) = links.find(name) else {
            return Some(self.not_offered_step(run, &links, name).await);
        };
        Some(match self.link_gate(run, id, &found, tool, input).await {
            Ok(Some(card)) => ToolStep::Show(Box::new(card)),
            Ok(None) => ToolStep::Link(Box::new(LinkCall::of(&found, name))),
            Err(refused) => ToolStep::error(refused),
        })
    }

    /// The step of a link tool's call the gate's card let through; `None` when the name is not
    /// a link's.
    pub(super) async fn allowed_link_step(&self, run: &Run, name: &str) -> Option<ToolStep> {
        let (link, _) = name.split_once('.')?;
        let links = self.turn_links(run).await;
        if !links.has_link(link) {
            return None;
        }
        Some(match links.find(name) {
            Some(found) => ToolStep::Link(Box::new(LinkCall::of(&found, name))),
            None => self.not_offered_step(run, &links, name).await,
        })
    }

    /// The step of a call of `name`, a tool of a link of the turn that the turn does not offer:
    /// held back for the person's review, an error that says so and one notice line (not
    /// repeated while it stands); otherwise `unknown tool`, as for a tool the person turned off.
    async fn not_offered_step(&self, run: &Run, links: &LinkSnapshot, name: &str) -> ToolStep {
        let Some((link, tool)) = links.held_back(name) else {
            return unknown(name);
        };
        let notice = LinkNotice::held_back(link, &[tool]);
        if let Err(e) = self.tell_link_notices(run, &[notice]).await {
            eprintln!(
                "papote-core: turn {}: a link's notice was not kept: {e}",
                run.turn.id
            );
        }
        ToolStep::error(held_back_result(name))
    }

    /// The gate on a link tool, as on a plugin's ([`Engine::plugin_gate`]): the level judges
    /// `tool:<link>.<tool>` at the tool's size on the link; **Ask** holds the call on the
    /// card, **Deny** refuses it; a tool that no rule asks about asks on its first use in the
    /// workspace until the person allows it there, unless the conversation never asks.
    async fn link_gate(
        &self,
        run: &Run,
        id: &ToolCallId,
        found: &FoundTool<'_>,
        tool: &str,
        input: &Value,
    ) -> Result<Option<Card>, String> {
        let link = found.link;
        let dotted = format!("{}.{tool}", link.id);
        let Some(as_plugin) = link.id.as_plugin_id() else {
            return Err(format!("unknown tool: {dotted}"));
        };
        let (verdict, _) = self.judge_tool(run, &as_plugin, tool);
        let first_use = match verdict.state {
            State::Deny => {
                return Err(format!(
                    "refused by the agent's approval level: {dotted} is not allowed here"
                ));
            }
            State::Ask => false,
            State::Allow => {
                if self.asks_nothing(run) || self.link_tool_allowed(run, &link.id, tool).await {
                    return Ok(None);
                }
                true
            }
        };
        let action = cut(
            &format!("{}: {tool}", link.name).replace(['\n', '\r'], " "),
            ACTION_MAX,
        );
        let mut details = arguments_details(input);
        details.push_str("\n\n");
        details.push_str(LINK_GATE_NOTE);
        if first_use {
            details.push_str("\n\n");
            details.push_str(LINK_FIRST_USE_NOTE);
        }
        let data = ConfirmationData {
            source: ConfirmSource::Gate,
            action,
            details,
            why: ConfirmWhy::ChangesWorkspace,
            tool: Some(dotted),
            host: None,
            first_use,
            plugin: None,
            target: None,
            warnings: Vec::new(),
            type_to_confirm: None,
            choices: Vec::new(),
            plans: None,
            account_card: false,
        };
        let text = fallback(&data);
        Ok(Some(self.new_card(
            &run.turn,
            Some(id.clone()),
            CardBody::Confirmation(data),
            text,
        )))
    }

    /// Whether the person allowed `tool` of `link` to run without asking in `run`'s workspace,
    /// read now; a store that cannot be read asks rather than lets the call through.
    async fn link_tool_allowed(&self, run: &Run, link: &LinkId, tool: &str) -> bool {
        let (Some(registry), Some(ws)) = (self.live_registry(), &run.conv.workspace) else {
            return false;
        };
        registry.allows(ws, link, tool).await.unwrap_or(false)
    }

    /// **Always allow** on a first-use card of a link tool: records `tool` as allowed for the
    /// link `link` in `ws`. `Ok(false)` when `link` is no link on there (the card is a
    /// plugin's: a link is never on beside a plugin of its id). While MCP servers are off, a
    /// link on there is refused with [`MCP_SERVERS_OFF`] rather than taken for a plugin's:
    /// whether it is on is read from the store, the switch only says whether it may be used.
    pub(super) async fn always_allow_link_tool(
        &self,
        ws: &WorkspaceSlug,
        link: &str,
        tool: &str,
    ) -> Result<bool, EngineError> {
        let (Some(registry), Ok(id)) = (self.links.registry.as_ref(), LinkId::parse(link)) else {
            return Ok(false);
        };
        let conflict = |e| EngineError::Conflict(format!("could not allow {link}.{tool}: {e}"));
        if !registry.is_on(ws, &id).await.map_err(conflict)? {
            return Ok(false);
        }
        if !self.mcp_servers_on() {
            return Err(EngineError::Conflict(MCP_SERVERS_OFF.into()));
        }
        registry.allow_tool(ws, &id, tool).await.map_err(conflict)?;
        Ok(true)
    }
}
