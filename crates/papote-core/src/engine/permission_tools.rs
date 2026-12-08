//! `papote.list_permissions` and `papote.request_permission` from the engine's side (wiki:
//! Permissions and approval levels › 7). The request is the act `plugin.grant:<plugin>:<item>`,
//! judged by the turn's level like step ③ of an access: Allow adds it, Ask holds the call on the
//! gate's card (the confirmed card runs [`Engine::apply_permission_call`]), Deny refuses it.

use super::Engine;
use super::drive::Run;
use super::tools::ToolStep;
use crate::card::CardBody;
use crate::confirm;
use crate::ids::{ToolCallId, WorkspaceSlug};
use crate::permission_items::{Item, Kind, State};
use crate::permission_tools::{self as tools, Listed, OwnerLists, PermissionRequest, Standing};
use crate::plugin::grant_items::GrantOrigin;
use crate::plugin::names::CORE_ID;
use crate::plugin::refused::Addition;
use serde_json::Value;

/// What `papote.request_permission` refuses before any card, for an item that stands as
/// `standing` against `owner`'s lists.
fn refusal_of(standing: Standing, request: &PermissionRequest) -> Option<String> {
    match standing {
        Standing::Granted => Some(format!(
            "already granted: {} is in {}'s Granted list",
            request.item, request.plugin
        )),
        Standing::Blocked => Some(format!("blocked by the person: {}", request.item)),
        Standing::Open => None,
    }
}

impl Engine {
    /// The Granted and Blocked items of `owner` (a plugin added to `ws`, or `papote`).
    async fn lists_of(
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
                .map(|item| Listed { item, origin: None })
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
                Listed { item, origin }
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

    /// The request of a `papote.request_permission` call, checked against the owner's lists as
    /// they are now; the call's error result when it is malformed, already granted or blocked.
    async fn open_request(
        &self,
        ws: &WorkspaceSlug,
        input: &Value,
    ) -> Result<PermissionRequest, ToolStep> {
        let request = tools::parse_request(input).map_err(ToolStep::error)?;
        let (granted, blocked) = self
            .lists_of(ws, &request.plugin)
            .await
            .map_err(ToolStep::error)?;
        let granted: Vec<Item> = granted.into_iter().map(|l| l.item).collect();
        match refusal_of(tools::standing(&request.item, &granted, &blocked), &request) {
            Some(why) => Err(ToolStep::error(why)),
            None => Ok(request),
        }
    }

    /// `papote.request_permission`: judged as `plugin.grant:<plugin>:<item>` by the turn's level.
    pub(super) async fn request_permission_tool(
        &self,
        run: &Run,
        ws: &WorkspaceSlug,
        id: &ToolCallId,
        input: &Value,
    ) -> ToolStep {
        let request = match self.open_request(ws, input).await {
            Ok(r) => r,
            Err(refused) => return refused,
        };
        let wrapped = match Item::grant(&request.plugin, &request.item) {
            Ok(w) => w,
            Err(e) => return ToolStep::error(format!("invalid params: {e}")),
        };
        let size = run.sizes.size_of(&request.item);
        match run.level.decide_item(&wrapped, size).state {
            State::Deny => ToolStep::error(format!(
                "refused by the agent's approval level: it may not add {} to {}",
                request.item, request.plugin
            )),
            State::Allow => {
                let origin = GrantOrigin::Level {
                    level: run.choice.approval_mode.to_string(),
                    conversation: Some(run.conv.id.to_string()),
                };
                self.apply_permission(ws, &request, origin, false).await
            }
            State::Ask => {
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
        }
    }

    /// Runs a `papote.request_permission` call the person confirmed on the gate's card: the
    /// lists are read again, since they may have changed while the card waited.
    pub(super) async fn apply_permission_call(&self, run: &Run, input: &Value) -> ToolStep {
        let Some(ws) = &run.conv.workspace else {
            return ToolStep::error(format!("unknown tool: {}", tools::REQUEST_PERMISSION));
        };
        let request = match self.open_request(ws, input).await {
            Ok(r) => r,
            Err(refused) => return refused,
        };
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
        match self
            .gateway
            .allow_item(ws, &request.plugin, &request.item, origin)
            .await
        {
            Ok(changed) => ToolStep::ok(tools::granted_text(request, changed, asked)),
            Err(e) => ToolStep::error(format!(
                "cannot add {} to {}: {e}",
                request.item, request.plugin
            )),
        }
    }
}
