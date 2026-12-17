//! `papote.list_permissions` and `papote.request_permission` from the engine's side (wiki:
//! Permissions and approval levels › 7). The request is the act `plugin.grant:<plugin>:<item>`,
//! judged by the turn's level like step ③ of an access: Allow adds it, Ask holds the call on the
//! gate's card (the confirmed card runs [`Engine::apply_permission_call`]), Deny refuses it.
//!
//! What a request comes to is worked out by [`crate::permission_outcome::outcome`], the function
//! the results that report a missing grant word their next step from ([`Engine::grant_gaps`],
//! [`Engine::refusal_line`]).

use super::Engine;
use super::drive::Run;
use super::permission_accounts::account_outcome;
use super::tools::ToolStep;
use crate::card::CardBody;
use crate::confirm;
use crate::ids::{ToolCallId, WorkspaceSlug};
use crate::permission_items::{Item, Kind};
use crate::permission_outcome::{
    Gap, Outcome, gaps, gaps_text, outcome, refusal_result, settings_place,
};
use crate::permission_tools::{self as tools, Listed, OwnerLists, PermissionRequest};
use crate::plugin::grant_items::GrantOrigin;
use crate::plugin::names::CORE_ID;
use crate::plugin::refused::{Addition, Refusal};
use serde_json::Value;

/// What `papote.request_permission` answers a request that `outcome` refuses with no card: the
/// item is granted already, the person blocked it, or the level denies adding it. The last two
/// say who alone can act, and where. `None` for a request that goes on.
fn refusal_of(outcome: Outcome, request: &PermissionRequest) -> Option<String> {
    let settings = settings_place(&request.plugin);
    match outcome {
        Outcome::Granted => Some(format!(
            "already granted: {} is in {}'s Granted list",
            request.item, request.plugin
        )),
        Outcome::Blocked => Some(format!(
            "blocked by the person: {}. Only they can unblock it, in {settings}.",
            request.item
        )),
        Outcome::Refused => Some(format!(
            "refused by the agent's approval level: it may not add {} to {}. Only the person \
             can add it, in {settings}.",
            request.item, request.plugin
        )),
        Outcome::AtOnce | Outcome::Card => None,
    }
}

impl Engine {
    /// The Granted and Blocked items of `owner` (a plugin added to `ws`, or `papote`), each
    /// granted account with its scopes.
    pub(super) async fn lists_of(
        &self,
        ws: &WorkspaceSlug,
        owner: &str,
    ) -> Result<(Vec<Listed>, Vec<Item>), String> {
        if owner == CORE_ID {
            let ports = self.command_ports().map_err(|e| e.to_string())?;
            let grant = ports
                .grants
                .core_grant(ws)
                .await
                .map_err(|e| e.to_string())?;
            let granted = grant
                .granted_items()
                .into_iter()
                .map(|item| Listed {
                    item,
                    origin: None,
                    scopes: Vec::new(),
                })
                .collect();
            return Ok((granted, grant.blocked));
        }
        let added = self
            .ports
            .store
            .added_plugins(ws)
            .await
            .map_err(|e| e.to_string())?;
        let grant = added
            .iter()
            .find(|g| g.plugin.as_str() == owner)
            .ok_or_else(|| format!("plugin {owner} is not added to this workspace"))?;
        let granted = grant
            .granted_items()
            .into_iter()
            .map(|item| {
                let origin = Some(grant.origin_of(&item));
                let scopes = grant.account_scopes(&item);
                Listed {
                    item,
                    origin,
                    scopes,
                }
            })
            .collect();
        Ok((granted, grant.blocked_items().to_vec()))
    }

    /// `papote.list_permissions`: what each plugin (or the one named) may reach, and the
    /// conversation's level.
    pub(super) async fn list_permissions_tool(
        &self,
        run: &Run,
        ws: &WorkspaceSlug,
        input: &Value,
    ) -> ToolStep {
        let only = match tools::parse_list(input) {
            Ok(p) => p,
            Err(e) => return ToolStep::error(e),
        };
        let owners: Vec<String> = match only {
            Some(owner) => vec![owner],
            None => {
                let added = match self.ports.store.added_plugins(ws).await {
                    Ok(a) => a,
                    Err(e) => return ToolStep::error(e.to_string()),
                };
                added
                    .iter()
                    .map(|g| g.plugin.as_str().to_owned())
                    .chain(std::iter::once(CORE_ID.to_owned()))
                    .collect()
            }
        };
        let mut lists = Vec::new();
        for owner in owners {
            match self.lists_of(ws, &owner).await {
                Ok((granted, blocked)) => lists.push(OwnerLists {
                    owner,
                    granted,
                    blocked,
                }),
                // Papote's own, when commands are not available here: nothing to list.
                Err(_) if owner == CORE_ID => {}
                Err(e) => return ToolStep::error(e),
            }
        }
        match tools::listing(&lists, &run.level, &run.sizes) {
            Ok(text) => ToolStep::ok(text),
            Err(e) => ToolStep::error(e),
        }
    }

    /// The Granted and Blocked items of `owner` (a plugin added to `ws`, or `papote`), as the
    /// plain lists an access, a request and [`Engine::grant_gaps`] are judged against.
    async fn item_lists(
        &self,
        ws: &WorkspaceSlug,
        owner: &str,
    ) -> Result<(Vec<Item>, Vec<Item>), String> {
        let (granted, blocked) = self.lists_of(ws, owner).await?;
        Ok((granted.into_iter().map(|l| l.item).collect(), blocked))
    }

    /// The request of a `papote.request_permission` call and what comes of it as the owner's
    /// lists and the turn's level stand now; the call's error result when it is malformed or
    /// its plugin is not added here.
    async fn judged_request(
        &self,
        run: &Run,
        ws: &WorkspaceSlug,
        input: &Value,
    ) -> Result<(PermissionRequest, Outcome), ToolStep> {
        let request = tools::parse_request(input).map_err(ToolStep::error)?;
        if request.item.kind() == Kind::Account {
            let request = self
                .resolve_account(request)
                .await
                .map_err(ToolStep::error)?;
            let (granted, blocked) = self
                .lists_of(ws, &request.plugin)
                .await
                .map_err(ToolStep::error)?;
            let outcome = account_outcome(
                run,
                &request.plugin,
                &request.item,
                &request.scopes,
                &granted,
                &blocked,
            )
            .map_err(|e| ToolStep::error(format!("invalid params: {e}")))?;
            return Ok((request, outcome));
        }
        let (granted, blocked) = self
            .item_lists(ws, &request.plugin)
            .await
            .map_err(ToolStep::error)?;
        let outcome = outcome(
            &request.plugin,
            &request.item,
            &granted,
            &blocked,
            &run.level,
            &run.sizes,
        )
        .map_err(|e| ToolStep::error(format!("invalid params: {e}")))?;
        Ok((request, outcome))
    }

    /// `papote.request_permission`: judged as `plugin.grant:<plugin>:<item>` by the turn's level.
    pub(super) async fn request_permission_tool(
        &self,
        run: &Run,
        ws: &WorkspaceSlug,
        id: &ToolCallId,
        input: &Value,
    ) -> ToolStep {
        let (request, outcome) = match self.judged_request(run, ws, input).await {
            Ok(judged) => judged,
            Err(refused) => return refused,
        };
        if let Some(why) = refusal_of(outcome, &request) {
            return ToolStep::error(why);
        }
        if outcome == Outcome::AtOnce {
            let origin = GrantOrigin::Level {
                level: run.choice.approval_mode.to_string(),
                conversation: Some(run.conv.id.to_string()),
            };
            return self.apply_permission(ws, &request, origin, false).await;
        }
        let size = run.sizes.size_of_account(&request.item, &request.scopes);
        let data = tools::confirmation(&request, size);
        let text = confirm::fallback(&data);
        let card = self.new_card(
            &run.turn,
            Some(id.clone()),
            CardBody::Confirmation(data),
            text,
        );
        ToolStep::Show(Box::new(card))
    }

    /// Runs a `papote.request_permission` call the person confirmed on the gate's card: the
    /// lists are read again, since they may have changed while the card waited. The level has
    /// no more say: it asked, and the person answered.
    pub(super) async fn apply_permission_call(&self, run: &Run, input: &Value) -> ToolStep {
        let Some(ws) = &run.conv.workspace else {
            return ToolStep::error(format!("unknown tool: {}", tools::REQUEST_PERMISSION));
        };
        let (request, outcome) = match self.judged_request(run, ws, input).await {
            Ok(judged) => judged,
            Err(refused) => return refused,
        };
        if let (Outcome::Granted | Outcome::Blocked, Some(why)) =
            (outcome, refusal_of(outcome, &request))
        {
            return ToolStep::error(why);
        }
        self.apply_permission(ws, &request, GrantOrigin::Person, true)
            .await
    }

    async fn apply_permission(
        &self,
        ws: &WorkspaceSlug,
        request: &PermissionRequest,
        origin: GrantOrigin,
        asked: bool,
    ) -> ToolStep {
        if request.plugin == CORE_ID {
            let name = request.item.target().to_owned();
            let addition = match request.item.kind() {
                Kind::Program => Addition::Program(name),
                Kind::Network => Addition::Network(name),
                // `parse_request` admits only these two for Papote; kept so a change there
                // cannot turn another kind into a host.
                _ => return ToolStep::error("Papote's own permissions are programs and hosts"),
            };
            return match self.allow_core_always(ws, &addition).await {
                Ok(()) => ToolStep::ok(tools::granted_text(request, true, asked)),
                Err(e) => {
                    ToolStep::error(format!("cannot add {} to Papote's own: {e}", request.item))
                }
            };
        }
        let allowed = if request.item.kind() == Kind::Account {
            self.gateway
                .allow_account(ws, &request.plugin, &request.item, &request.scopes, origin)
                .await
        } else {
            self.gateway
                .allow_item(ws, &request.plugin, &request.item, origin)
                .await
        };
        match allowed {
            Ok(changed) => ToolStep::ok(tools::granted_text(request, changed, asked)),
            Err(e) => ToolStep::error(format!(
                "cannot add {} to {}: {e}",
                request.item, request.plugin
            )),
        }
    }
}

/// What a plugin asks for that its grant in the conversation's workspace lacks, and what asking
/// for it would come to at the turn's level: the note a result ends with after a source is read
/// again, a plugin is restarted or one already added is proposed, and the line of a tool's
/// refusal. So the agent reads its next step in the result: `papote.request_permission`, which
/// adds the item or shows the card, or the person, when the level refuses or they blocked the
/// item. A note never fails its call: with the lists unreadable or the manifest not found,
/// nothing is said.
impl Engine {
    /// What asking to add `item` to `owner` (a plugin added to `ws`, or `papote`) would come to
    /// now, at `run`'s level; `None` when its lists cannot be read or no such request can be
    /// made.
    async fn outcome_of(
        &self,
        run: &Run,
        ws: &WorkspaceSlug,
        owner: &str,
        item: &Item,
    ) -> Option<Outcome> {
        let (granted, blocked) = self.item_lists(ws, owner).await.ok()?;
        outcome(owner, item, &granted, &blocked, &run.level, &run.sizes).ok()
    }

    /// The items `plugin`'s manifest requests, as found now, that its grant in `ws` does not
    /// cover, each with what asking for it would come to at `run`'s level. An `optional` item
    /// is left out: the add card offered it and the person may have left it unticked, which is
    /// not something to ask them again. Empty when the plugin is not found or not added there.
    pub(super) async fn grant_gaps(&self, run: &Run, ws: &WorkspaceSlug, plugin: &str) -> Vec<Gap> {
        let (accounts, requested): (Vec<_>, Vec<_>) = match self.ports.plugins.found().get(plugin) {
            Some(manifest) => manifest
                .requests
                .iter()
                .filter(|r| !r.optional)
                .map(|r| (r.item.clone(), r.scopes.clone()))
                .partition(|(item, _)| item.kind() == Kind::Account),
            None => return Vec::new(),
        };
        let requested: Vec<Item> = requested.into_iter().map(|(item, _)| item).collect();
        let mut out = Vec::new();
        if !requested.is_empty()
            && let Ok((granted, blocked)) = self.item_lists(ws, plugin).await
        {
            out = gaps(
                plugin, &requested, &granted, &blocked, &run.level, &run.sizes,
            );
        }
        out.extend(self.account_gaps(run, ws, plugin, &accounts).await);
        out
    }

    /// [`Engine::grant_gaps`] as the lines a result ends with; `None` when the grant covers
    /// what the manifest asks.
    pub(super) async fn gaps_note(
        &self,
        run: &Run,
        ws: &WorkspaceSlug,
        plugin: &str,
    ) -> Option<String> {
        gaps_text(plugin, &self.grant_gaps(run, ws, plugin).await)
    }

    /// The line a tool's result has for `refusal`, raised after the call: what the level would
    /// do with a request for the item, where that changes what the agent does next
    /// ([`refusal_result`]); else the refusal's own line. A file has no item of its own here.
    pub(super) async fn refusal_line(&self, run: &Run, refusal: &Refusal) -> String {
        let (Some(ws), Some(item)) = (&run.conv.workspace, refusal.item()) else {
            return refusal.tool_result();
        };
        match self
            .outcome_of(run, ws, refusal.plugin.as_str(), &item)
            .await
        {
            Some(outcome) => refusal_result(refusal, &item, outcome),
            None => refusal.tool_result(),
        }
    }
}
