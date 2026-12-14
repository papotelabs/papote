//! `papote.link_mcp` in the loop (wiki: External MCP servers › Adding from an agent): the call
//! shows a `link-mcp` card, or answers at once (already linked here, a refused argument); the
//! card's **Link** makes the link through [`create_link`], the function `mcp.add` uses, from
//! the card's data and the person's draft, and turns it on in the conversation's workspace.
//!
//! No request reaches the proposed server from the call: only the records are read. The
//! person's **Test** (`mcp.test`) or **Link** is the first.
//!
//! While the `mcpServers` experimental feature is off the call is refused with
//! [`MCP_SERVERS_OFF`], and so is the **Link** of a card shown before it was turned off (the
//! card stays pending; **Decline** still works).

use super::drive::Run;
use super::propose::DECLINE_REASON_MAX;
use super::tools::ToolStep;
use super::{Engine, EngineError};
use crate::card::{CardBody, CardOutcome, CardStatus};
use crate::conversation::Conversation;
use crate::ids::{RunId, ToolCallId, WorkspaceSlug};
use crate::link::id::{check_enable_link, check_new_link_id};
use crate::link::{Link, LinkDraft, LinkError, LinkField, LinkId, LinkPorts, NewLink, create_link};
use crate::link_mcp::{
    LINK_MCP, LinkMcpArgs, LinkMcpChoice, LinkMcpData, LinkMcpDecision, LinkMcpOutcome,
    MCP_SERVERS_OFF, free_id, id_from_name, parse_link_mcp, same_url,
};
use serde_json::Value;

/// The base of an id made for a name that gives none (`"123"`).
const FALLBACK_ID: &str = "link";

/// The person's answer to a `link-mcp` card, as `card.answer` carried it.
pub(super) struct LinkMcpAnswer<'a> {
    pub choice: LinkMcpChoice,
    pub reason: Option<&'a str>,
    pub draft: Option<&'a LinkDraft>,
    pub tools: Option<&'a [String]>,
    pub local_confirmed: bool,
}

type Settled = (CardStatus, Option<CardOutcome>);

impl Engine {
    /// What a `papote.link_mcp` call does: a card for a new link, or for a link already
    /// defined but off in the workspace; `Already linked.` when one of the same address is on
    /// here. Unknown outside a workspace or without links, where it is not offered.
    pub(super) async fn link_mcp(&self, run: &Run, id: &ToolCallId, input: &Value) -> ToolStep {
        let (Some(ws), Some(ports)) = (&run.conv.workspace, self.link_ports()) else {
            return ToolStep::error(format!("unknown tool: {LINK_MCP}"));
        };
        if !self.mcp_servers_on() {
            return ToolStep::error(MCP_SERVERS_OFF);
        }
        let args = match parse_link_mcp(input) {
            Ok(args) => args,
            Err(e) => return ToolStep::error(e),
        };
        let data = match link_card(ports, ws, &args).await {
            Ok(Some(data)) => data,
            Ok(None) => return ToolStep::ok("Already linked."),
            Err(e) => return ToolStep::error(e),
        };
        let fallback = data.fallback();
        ToolStep::Show(Box::new(self.new_card(
            &run.turn,
            Some(id.clone()),
            CardBody::LinkMcp(Box::new(data)),
            fallback,
        )))
    }

    /// The person's choice on a `link-mcp` card of `turn`: its status and outcome. **Link**
    /// makes the link (or turns an existing one on) and lets the turn's next step offer its
    /// tools. A link that cannot be made as things stand (a plugin of its id added here, the
    /// existing link removed or moved) is a `failed` outcome; what the person can mend on the
    /// card (a field, the server unreachable, a sign-in, a locked store) is an error, and the
    /// card stays pending with its words.
    pub(super) async fn answer_link_mcp(
        &self,
        conv: &Conversation,
        turn: &RunId,
        data: &LinkMcpData,
        answer: LinkMcpAnswer<'_>,
    ) -> Result<Settled, EngineError> {
        if answer.choice == LinkMcpChoice::Decline {
            let reason = answer.reason.map(str::trim).filter(|r| !r.is_empty());
            if reason.is_some_and(|r| r.chars().count() > DECLINE_REASON_MAX) {
                return Err(EngineError::Invalid(format!(
                    "the reason must be at most {DECLINE_REASON_MAX} characters"
                )));
            }
            let reason = reason.map(str::to_owned);
            return Ok(settled(LinkMcpDecision::Declined, reason, Vec::new()));
        }
        // Turned off since the card was shown: the person can turn it on and press Link again.
        if !self.mcp_servers_on() {
            return Err(EngineError::Conflict(MCP_SERVERS_OFF.into()));
        }
        let failed = |why: String| Ok(settled(LinkMcpDecision::Failed, Some(why), Vec::new()));
        let Some(ws) = &conv.workspace else {
            return failed("this conversation is in no workspace".into());
        };
        let Some(ports) = self.link_ports() else {
            return failed("MCP links are not available here".into());
        };
        let made = if data.existing {
            turn_on(ports, ws, data).await
        } else {
            let draft = card_draft(data, &answer)?;
            let tools = answer.tools.ok_or_else(|| EngineError::InvalidField {
                field: LinkField::Tools,
                message: "tools: the tools to turn on, as a Test listed them".into(),
            })?;
            let new = NewLink {
                draft: &draft,
                tools,
                workspace: Some(ws),
            };
            create_link(ports, new).await
        };
        match made {
            Ok(link) => {
                // Its tools count from the turn's next step, as an added plugin's do.
                self.forget_links(turn);
                let tools = link
                    .tools
                    .iter()
                    .filter(|t| t.offered())
                    .map(|t| format!("{}.{}", link.id, t.name))
                    .collect();
                Ok(settled(LinkMcpDecision::Linked, None, tools))
            }
            Err(LinkError::Refused(why)) => failed(why),
            Err(LinkError::NotFound(id)) => failed(format!("the MCP link {id} was removed")),
            Err(e) => Err(pending(e)),
        }
    }
}

fn settled(decision: LinkMcpDecision, reason: Option<String>, tools: Vec<String>) -> Settled {
    let status = match decision {
        LinkMcpDecision::Declined => CardStatus::Declined,
        LinkMcpDecision::Linked | LinkMcpDecision::Failed => CardStatus::Answered,
    };
    let outcome = LinkMcpOutcome {
        decision,
        reason,
        tools,
    };
    (status, Some(CardOutcome::LinkMcp(outcome)))
}

/// What a failed **Link** answers while the card stays pending: a field to mend is invalid,
/// a locked secret store its own error (the shell's unlock), the rest (unreachable, sign-in,
/// the store) a conflict, in the link's words.
fn pending(e: LinkError) -> EngineError {
    match e {
        LinkError::Invalid(words) => EngineError::Invalid(words),
        LinkError::InvalidField { field, words } => EngineError::InvalidField {
            field,
            message: words,
        },
        LinkError::LocalAddress { words, .. } => EngineError::InvalidField {
            field: LinkField::LocalAddress,
            message: words,
        },
        LinkError::SecretStoreLocked => EngineError::SecretStoreLocked,
        other => EngineError::Conflict(other.to_string()),
    }
}

/// The card for `args`: `None` when a link of the same address is on in `ws` already, an
/// existing link's card when one is defined but off here, else a new link's under the id the
/// agent suggests (refused when taken) or one made from the name.
async fn link_card(
    ports: &LinkPorts,
    ws: &WorkspaceSlug,
    args: &LinkMcpArgs,
) -> Result<Option<LinkMcpData>, String> {
    let unread = |e: LinkError| format!("the MCP links could not be read: {e}");
    let links = ports.store.links().await.map_err(unread)?;
    let on = ports.store.enabled(ws).await.map_err(unread)?;
    let same: Vec<&Link> = links
        .iter()
        .filter(|l| same_url(&l.url, &args.url))
        .collect();
    if same.iter().any(|l| on.iter().any(|w| w.link == l.id)) {
        return Ok(None);
    }
    if let Some(link) = same.first() {
        return Ok(Some(LinkMcpData::existing(link, &args.reason)));
    }
    let found = ports.plugins.found();
    let is_link = |id: &LinkId| links.iter().any(|l| &l.id == id);
    let id = match &args.id {
        Some(given) => {
            let id = LinkId::parse(given).map_err(|e| format!("invalid id: {e}"))?;
            check_new_link_id(&id, found.iter())?;
            if is_link(&id) {
                return Err(format!("invalid id: a link of id {id} already exists"));
            }
            id
        }
        None => {
            let base = id_from_name(&args.name)
                .or_else(|| LinkId::parse(FALLBACK_ID).ok())
                .ok_or("invalid id: give one")?;
            let free = |id: &LinkId| !is_link(id) && check_new_link_id(id, found.iter()).is_ok();
            free_id(&base, free).ok_or_else(|| {
                format!("invalid id: {base} and its numbered forms are taken, give another")
            })?
        }
    };
    Ok(Some(LinkMcpData::proposed(args, id)))
}

/// **Turn on here** for a link already defined: refused when it was removed, when its address
/// is no longer the card's, or when a plugin of its id is added in `ws`.
async fn turn_on(
    ports: &LinkPorts,
    ws: &WorkspaceSlug,
    data: &LinkMcpData,
) -> Result<Link, LinkError> {
    let link = ports
        .store
        .link(&data.id)
        .await?
        .ok_or_else(|| LinkError::NotFound(data.id.clone()))?;
    if !same_url(&link.url, &data.url) {
        return Err(LinkError::Refused(format!(
            "the address of {} changed since the card was shown",
            link.id
        )));
    }
    let added = ports.plugins.added(ws).await?;
    check_enable_link(&link.id, added.iter()).map_err(LinkError::Refused)?;
    ports.store.set_enabled(ws, &link.id, true).await?;
    Ok(link)
}

/// The draft **Link** makes: the person's, else the card's data as shown; its address is
/// always the card's, and a local address counts only with the person's tick.
fn card_draft(data: &LinkMcpData, answer: &LinkMcpAnswer<'_>) -> Result<LinkDraft, EngineError> {
    let mut draft = match answer.draft {
        Some(draft) => draft.clone(),
        None => LinkDraft {
            id: data.id.to_string(),
            name: data.name.clone(),
            url: data.url.clone(),
            auth: data.auth,
            header_name: None,
            client_id: None,
            local_address: None,
            call_timeout_seconds: None,
            secret: None,
        },
    };
    if draft.url != data.url {
        return Err(EngineError::InvalidField {
            field: LinkField::Url,
            message: format!("the address is the card's: {}", data.url),
        });
    }
    match (answer.local_confirmed, draft.local_address) {
        (true, None) => draft.local_address = data.local.map(|l| l.address),
        (false, Some(address)) => {
            return Err(EngineError::InvalidField {
                field: LinkField::LocalAddress,
                message: format!("{address} needs the person's confirmation (localConfirmed)"),
            });
        }
        _ => {}
    }
    Ok(draft)
}
