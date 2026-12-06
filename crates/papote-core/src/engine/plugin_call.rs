//! A plugin's tool call through the host: its result, the card it carried, the images it
//! returned (kept as attachments, [`super::tool_images`]) and the `permission-refused` cards
//! of what the sandbox refused it.

use super::drive::Run;
use super::{Engine, EngineError};
use crate::card::{Card, CardBody};
use crate::ids::ToolCallId;
use crate::message::{ToolFailure, ToolImage};
use crate::plugin::mcp::{ReturnedImage, ToolOutcome};
use crate::plugin::names::{GrantOwner, PluginId};
use crate::plugin::refused::RefusedResource;
use crate::plugin::{ConversationRef, PluginError};
use serde_json::Value;

/// Most programs one call lends itself in a conversation set to never ask.
const NEVER_ASKS_PROGRAMS_MAX: usize = 5;

/// Most hosts one call lends itself in a conversation set to never ask.
const NEVER_ASKS_HOSTS_MAX: usize = 5;

/// How a plugin's tool call ended: its result, the cards it raised and its images.
pub(super) struct PluginEnded {
    pub content: String,
    pub is_error: bool,
    pub cards: Vec<Card>,
    pub failure: Option<ToolFailure>,
    /// Saved as unsent attachments of the conversation; the result's commit ties them.
    pub images: Vec<ToolImage>,
    /// The origin gate's card when the call's `open` waits for the person
    /// ([`super::origin_gate`]), the terminal gate's when its `terminal.create` does
    /// ([`super::terminal_gate`]), or the run gate's when its `run.start` or `run.stop` does
    /// ([`super::run_gate`]): the result is dropped and the turn waits on it.
    pub held: Option<Box<Card>>,
}

impl PluginEnded {
    pub(super) fn failed(content: String) -> Self {
        Self {
            content,
            is_error: true,
            cards: Vec::new(),
            failure: None,
            images: Vec::new(),
            held: None,
        }
    }
}

impl Engine {
    /// Calls a plugin's tool. A failure is the call's error result; a card in the result is
    /// returned as a record that waits for nobody (`status: null`), saved with the result.
    /// When the sandbox refused the call something a grant would cure, the result is that
    /// refusal's error text and a `permission-refused` card is returned for each new target
    /// ([`Engine::refused_cards`]); its images are then dropped unsaved.
    pub(super) async fn call_plugin(
        &self,
        run: &Run,
        id: &ToolCallId,
        plugin: &PluginId,
        tool: &str,
        input: &Value,
    ) -> Result<PluginEnded, EngineError> {
        // Outside any workspace no plugin tool was offered; a call to one is refused.
        let Some(slug) = &run.conv.workspace else {
            let refused = format!("unknown tool: {plugin}.{tool} (no plugins outside a workspace)");
            return Ok(PluginEnded::failed(refused));
        };
        let never_asks = !run.choice.approval_mode.asks_important();
        // `_meta["papote/workingFolder"]` of the call: the conversation's own folder, else the
        // workspace's.
        let folder = self.working_folder_of(&run.conv).await?;
        // The title as saved now: a title given while the turn runs is not in `run.conv`.
        let title = match self.ports.store.conversation(&run.conv.id).await? {
            Some(conv) => conv.title,
            None => run.conv.title.clone(),
        };
        let caller = ConversationRef {
            id: &run.conv.id,
            title: &title,
        };
        // Whether a terminal it creates must wait for the person (`super::terminal_gate`).
        let terminal_asks = self.terminal_asks(run, id).await?;
        // Whether a run it starts, or another's it stops, must too (`super::run_gate`).
        let run_asks = self.run_asks(run, id).await?;
        let mut lent = 0;
        let mut programs_lent = 0;
        let mut missing: Vec<String> = Vec::new();
        let owner = GrantOwner::from(plugin);
        let (outcome, refused, held, gate_held) = loop {
            if never_asks {
                // What the conversation was lent earlier is lent to the runner for this call.
                self.lend_for_call(run, slug, plugin);
            }
            let (outcome, refused, held, gated) = {
                let ticket = self.refusals.begin(slug, plugin);
                let origin = self.origins.begin(&run.conv.id, plugin);
                let creates = self.terminals.begin(&run.conv.id, plugin, terminal_asks);
                let runs = self.runs.begin(&run.conv.id, plugin, run_asks);
                let outcome = self
                    .ports
                    .plugins
                    .call_tool_titled(caller, folder.as_deref(), slug, plugin, tool, input)
                    .await;
                let gated = (creates.take(), runs.take());
                (outcome, ticket.take(), origin.take(), gated)
            };
            if never_asks {
                self.withdraw_for_call(run, slug, plugin);
            }
            // Never ask: a program the sandbox refused the plugin is found on the machine and
            // lent to the conversation (never written to the grant), and the call runs again;
            // a program not found is no refusal a grant could cure.
            let mut again = false;
            let mut refused = refused;
            if never_asks {
                let mut rest = Vec::new();
                for r in refused {
                    let program = r.resource == RefusedResource::Program
                        && r.plugin == owner
                        && r.addition().is_ok();
                    if !program || programs_lent >= NEVER_ASKS_PROGRAMS_MAX {
                        rest.push(r);
                    } else if self
                        .never_ask_lend(run, slug, &owner, &r.target)
                        .await
                        .is_some()
                    {
                        let entry = crate::plugin::grant_log::never_ask(slug, &owner, &r.target);
                        self.gateway.log_grant(&[entry]);
                        programs_lent += 1;
                        again = true;
                    } else if !missing.contains(&r.target) {
                        missing.push(r.target);
                    }
                }
                refused = rest;
            }
            // Never ask: the host is lent to the conversation, as Allow once does, and the
            // call runs again; a few times at most (a redirect to another host holds again), so
            // a host that stays held cannot loop.
            let hold_lent = match &held {
                Some(hold) if never_asks && lent < NEVER_ASKS_HOSTS_MAX => {
                    self.origins.lend(&run.conv.id, &hold.host);
                    lent += 1;
                    true
                }
                _ => false,
            };
            if again || hold_lent {
                continue;
            }
            break (outcome, refused, held, gated);
        };
        if let Some(hold) = held {
            let mut ended = PluginEnded::failed(String::new());
            ended.held = Some(Box::new(self.origin_card(run, id, plugin, tool, hold)));
            return Ok(ended);
        }
        let gate_card = match gate_held {
            (Some(hold), _) => Some(self.terminal_card(run, id, hold)),
            (None, Some(hold)) => Some(self.run_card(run, id, hold)),
            (None, None) => None,
        };
        if let Some(card) = gate_card {
            let mut ended = PluginEnded::failed(String::new());
            ended.held = Some(Box::new(card));
            return Ok(ended);
        }
        let (mut ended, returned) = self.plugin_result(run, id, plugin, tool, outcome);
        let dotted = format!("{plugin}.{tool}");
        if let Some((text, refusal_cards)) = self.refused_cards(run, id, &dotted, refused).await? {
            ended.cards.extend(refusal_cards);
            ended.content = text;
            ended.is_error = true;
            return Ok(ended);
        }
        if !missing.is_empty() {
            let lines: Vec<String> = missing
                .iter()
                .map(|p| format!("program not found: {p} (it is not on this machine)"))
                .collect();
            ended.content = lines.join("\n");
            ended.is_error = true;
            return Ok(ended);
        }
        let (images, notes) = self.keep_tool_images(&run.conv.id, returned).await?;
        ended.images = images;
        for note in notes {
            super::tool_images::push_line(&mut ended.content, &note);
        }
        Ok(ended)
    }

    fn plugin_result(
        &self,
        run: &Run,
        id: &ToolCallId,
        plugin: &PluginId,
        tool: &str,
        outcome: Result<ToolOutcome, PluginError>,
    ) -> (PluginEnded, Vec<ReturnedImage>) {
        match outcome {
            Err(PluginError::NotFound { .. }) => (
                PluginEnded::failed(format!("unknown tool: {plugin}.{tool}")),
                Vec::new(),
            ),
            Err(e) => (PluginEnded::failed(e.to_string()), Vec::new()),
            Ok(out) => {
                let card = out.card.map(|c| {
                    let mut card = self.new_card(
                        &run.turn,
                        Some(id.clone()),
                        CardBody::Plugin(c.card),
                        c.fallback,
                    );
                    card.owner = plugin.to_string();
                    card.status = None;
                    card
                });
                let ended = PluginEnded {
                    failure: (out.is_error && out.secret_store_locked)
                        .then_some(ToolFailure::SecretStoreLocked),
                    content: out.content,
                    is_error: out.is_error,
                    cards: card.into_iter().collect(),
                    images: Vec::new(),
                    held: None,
                };
                (ended, out.images)
            }
        }
    }
}
