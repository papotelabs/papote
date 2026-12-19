//! What **Allow once** and never-ask lend, and when a plugin's runner holds it (wiki: Core tools
//! and cards › `permission-refused`: Allow once "lends the target for the rest of the current
//! turn").
//!
//! A lend belongs to a turn (**Allow once**) or to a conversation set to never ask: one whose
//! level asks nothing of everyday acts ([`super::Engine::asks_nothing`]: *Only most important*
//! and *Never ask* as Papote ships them). The core's
//! command tool reads its lends per turn ([`Permits::core_lent`]). A plugin's runner is shared
//! by the whole workspace, so it is lent nothing between calls: each plugin call holds a
//! [`CallLend`] while it runs, and the runner is told the lends of the calls under way only,
//! each call's turn's (and its conversation's, when it never asks). The guard is dropped when
//! the call ends or is dropped by a Stop, and the runner is told again, so a lend never
//! outlives the calls of the turn that made it. Two calls of the same plugin in one workspace
//! that run at the same time share the runner, and so what either is lent.

use super::Engine;
use super::drive::Run;
use crate::ids::{CardId, ConversationId, RunId, WorkspaceSlug};
use crate::plugin::live_grant::Allowances;
use crate::plugin::names::{GrantOwner, PluginId};
use crate::plugin::refused::Addition;
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;

/// What **Allow once** lent, per turn, what never-ask lent, per conversation, the plugin calls
/// under way that may be lent them, and the notes waiting for each conversation's next step.
#[derive(Default)]
pub(super) struct Permits {
    lent: HashMap<RunId, Vec<Lent>>,
    /// Programs lent to a whole conversation set to never ask (the same lend as **Allow once**,
    /// kept for the conversation instead of the turn); read only while it still never asks,
    /// and dropped when its approval mode changes ([`Engine::forget_never_ask`]).
    conversation_lent: HashMap<ConversationId, Vec<Lent>>,
    /// The plugin calls under way, by ticket ([`CallLend`]).
    calls: HashMap<u64, CallOf>,
    next_call: u64,
    /// What each runner was last told is lent it; absent: nothing.
    told: HashMap<(WorkspaceSlug, PluginId), Allowances>,
    pub(super) notes: HashMap<ConversationId, Vec<String>>,
    /// How many of a conversation's first `notes` an outside agent's start was handed and has
    /// not yet been told sent ([`Engine::peek_notes`]): those may already be on their way, so
    /// [`Engine::withdraw_note`] leaves them. Stale after a start that failed, until the next
    /// peek: a withdrawal is then only more careful.
    pub(super) notes_in_flight: HashMap<ConversationId, usize>,
    pub(super) answering: HashSet<CardId>,
    /// The questions of runners held on a card, by the card ([`super::grant_hold`]): the
    /// answer to the card settles them.
    pub(super) waiting: HashMap<CardId, crate::plugin::grant_desk::Question>,
    /// What a **Confirm** of each account card grants, by the card, its question in
    /// `waiting` ([`super::grant_hold_account`]).
    pub(super) account_holds: HashMap<CardId, super::grant_hold_account::AccountHold>,
    /// The plugins' own `confirm.ask`s held on a card, by the card ([`super::plugin_confirm`]):
    /// the person's answer to the card is the plugin's.
    pub(super) confirms: HashMap<CardId, super::plugin_confirm::HeldAsk>,
    /// The conversations to end when a turn completes, marked by `conversation.end` with a
    /// plugin's card ([`super::end`]).
    pub(super) ends: HashMap<ConversationId, super::end::EndMark>,
    /// The programs the command tool found on `PATH` for each conversation, in the order first
    /// run: their folders make the clean environment's `PATH` of its later commands.
    core_found: HashMap<ConversationId, Vec<(String, PathBuf)>>,
    /// The conversations whose last save found a card of a turn in progress waiting for the
    /// person: their header is shown needing the person, whatever copy of it a publisher held
    /// ([`super::needs_you`]).
    pub(super) needs_you: HashSet<ConversationId>,
}

/// Most programs kept per conversation in [`Permits::core_programs`]; the oldest go first.
const CORE_FOUND_MAX: usize = 64;

/// One target lent to `plugin` in `workspace`, with where a program was found.
pub(super) struct Lent {
    workspace: WorkspaceSlug,
    plugin: GrantOwner,
    addition: Addition,
    path: Option<PathBuf>,
}

impl Lent {
    pub(super) fn new(
        workspace: WorkspaceSlug,
        plugin: GrantOwner,
        addition: Addition,
        path: Option<PathBuf>,
    ) -> Self {
        Self {
            workspace,
            plugin,
            addition,
            path,
        }
    }

    fn is_for(&self, workspace: &WorkspaceSlug, plugin: &GrantOwner) -> bool {
        &self.workspace == workspace && &self.plugin == plugin
    }
}

/// A plugin call under way: what it may be lent.
struct CallOf {
    workspace: WorkspaceSlug,
    plugin: GrantOwner,
    turn: RunId,
    /// Its conversation, when it never asks: what that conversation was lent too.
    never_asks: Option<ConversationId>,
}

impl Permits {
    /// What the calls under way of `plugin` in `workspace` are lent, together.
    fn lent_now(&self, workspace: &WorkspaceSlug, plugin: &GrantOwner) -> Allowances {
        let mut out = Allowances::default();
        for call in self.calls.values() {
            if &call.workspace != workspace || &call.plugin != plugin {
                continue;
            }
            let of_turn = self.lent.get(&call.turn).into_iter().flatten();
            let of_conversation = call
                .never_asks
                .as_ref()
                .and_then(|c| self.conversation_lent.get(c))
                .into_iter()
                .flatten();
            for lent in of_turn.chain(of_conversation) {
                if lent.is_for(workspace, plugin) {
                    out.lend(&lent.addition, lent.path.clone());
                }
            }
        }
        out
    }

    /// What the runner of `plugin` in `workspace` must be told now, when it differs from what
    /// it was told last; recorded as told.
    fn news_for(&mut self, workspace: &WorkspaceSlug, plugin: &PluginId) -> Option<Allowances> {
        let now = self.lent_now(workspace, &GrantOwner::from(plugin));
        let key = (workspace.clone(), plugin.clone());
        let before = self.told.get(&key).cloned().unwrap_or_default();
        if now == before {
            return None;
        }
        if now.is_empty() {
            self.told.remove(&key);
        } else {
            self.told.insert(key, now.clone());
        }
        Some(now)
    }

    /// The programs the command tool found for `conversation`, with where each was found, in
    /// the order first run.
    pub(super) fn core_programs(&self, conversation: &ConversationId) -> Vec<(String, PathBuf)> {
        self.core_found
            .get(conversation)
            .cloned()
            .unwrap_or_default()
    }

    /// The command tool found `program` at `path` for `conversation`: kept (the place found
    /// last wins), the oldest let go past [`CORE_FOUND_MAX`].
    pub(super) fn core_program_found(
        &mut self,
        conversation: &ConversationId,
        program: &str,
        path: PathBuf,
    ) {
        let kept = self.core_found.entry(conversation.clone()).or_default();
        kept.retain(|(name, _)| name != program);
        kept.push((program.to_owned(), path));
        if kept.len() > CORE_FOUND_MAX {
            kept.remove(0);
        }
    }

    /// What **Allow once** lent the core's command tool in `turn` (hosts). Only that turn's: a
    /// lend never reaches another conversation.
    pub(super) fn core_lent(&self, turn: &RunId) -> Vec<(Addition, Option<PathBuf>)> {
        self.lent
            .get(turn)
            .into_iter()
            .flatten()
            .filter(|l| l.plugin.is_core())
            .map(|l| (l.addition.clone(), l.path.clone()))
            .collect()
    }

    /// Drops what never-ask lent `conversation`.
    pub(super) fn forget_conversation(&mut self, conversation: &ConversationId) {
        self.conversation_lent.remove(conversation);
    }
}

/// A plugin call under way, which its turn's lends reach while it lives; the runner is told
/// again when it is dropped (the call ended, or a Stop dropped it).
pub(super) struct CallLend<'a> {
    engine: &'a Engine,
    ticket: u64,
    workspace: WorkspaceSlug,
    plugin: PluginId,
}

impl Drop for CallLend<'_> {
    fn drop(&mut self) {
        let now = {
            let mut permits = self.engine.permits();
            permits.calls.remove(&self.ticket);
            permits.news_for(&self.workspace, &self.plugin)
        };
        if let Some(now) = now {
            self.engine
                .gateway
                .set_allowed_once(&self.workspace, &self.plugin, now);
        }
    }
}

impl Engine {
    /// Tells the runner of `plugin` in `workspace` what the calls under way are lent, when it
    /// changed. The lock is let go before the host is told.
    fn tell_runner(&self, workspace: &WorkspaceSlug, plugin: &PluginId) {
        let now = self.permits().news_for(workspace, plugin);
        if let Some(now) = now {
            self.gateway.set_allowed_once(workspace, plugin, now);
        }
    }

    /// A call of `plugin` in `workspace` by `run` starts: until the guard is dropped, the
    /// runner is lent what the run's turn lent it, and what its conversation lent it when
    /// `never_asks`.
    pub(super) fn lend_for_call(
        &self,
        run: &Run,
        workspace: &WorkspaceSlug,
        plugin: &PluginId,
        never_asks: bool,
    ) -> CallLend<'_> {
        let ticket = {
            let mut permits = self.permits();
            let ticket = permits.next_call;
            permits.next_call = ticket.wrapping_add(1);
            permits.calls.insert(
                ticket,
                CallOf {
                    workspace: workspace.clone(),
                    plugin: GrantOwner::from(plugin),
                    turn: run.turn.id.clone(),
                    never_asks: never_asks.then(|| run.conv.id.clone()),
                },
            );
            ticket
        };
        self.tell_runner(workspace, plugin);
        CallLend {
            engine: self,
            ticket,
            workspace: workspace.clone(),
            plugin: plugin.clone(),
        }
    }

    /// **Allow once**: `lent` reaches the rest of `turn`; a call of the turn under way (one
    /// held on the card) has it at once.
    pub(super) fn lend_to_turn(&self, turn: RunId, lent: Lent) {
        let plugin = lent.plugin.plugin();
        let workspace = lent.workspace.clone();
        self.permits().lent.entry(turn).or_default().push(lent);
        // The core reads its lends per turn; a plugin's runner is told.
        if let Some(plugin) = plugin {
            self.tell_runner(&workspace, &plugin);
        }
    }

    /// The turn ended (completed or stopped): what it lent is dropped, and the runners of the
    /// calls still under way are told.
    pub(super) fn turn_over(&self, turn: &RunId) {
        self.forget_links(turn);
        let ended = self.permits().lent.remove(turn);
        let mut plugins: Vec<(WorkspaceSlug, PluginId)> = Vec::new();
        for l in ended.into_iter().flatten() {
            // The core's lends need no withdrawal: it reads them per turn.
            let Some(plugin) = l.plugin.plugin() else {
                continue;
            };
            let key = (l.workspace, plugin);
            if !plugins.contains(&key) {
                plugins.push(key);
            }
        }
        for (workspace, plugin) in plugins {
            self.tell_runner(&workspace, &plugin);
        }
    }

    /// Never ask: finds `program` on the machine (as **Allow once** does) and lends it to the
    /// run's conversation for `owner` in `workspace`, never writing a grant. `None` when it is
    /// not found.
    pub(super) async fn never_ask_lend(
        &self,
        run: &Run,
        workspace: &WorkspaceSlug,
        owner: &GrantOwner,
        program: &str,
    ) -> Option<PathBuf> {
        let path = self.gateway.locate_program(program).await?;
        let mut permits = self.permits();
        let kept = permits
            .conversation_lent
            .entry(run.conv.id.clone())
            .or_default();
        kept.retain(|l| {
            !(&l.plugin == owner && matches!(&l.addition, Addition::Program(n) if n == program))
        });
        kept.push(Lent::new(
            workspace.clone(),
            owner.clone(),
            Addition::Program(program.to_owned()),
            Some(path.clone()),
        ));
        Some(path)
    }

    /// The conversation's approval mode changed: what never-ask lent it goes, so a program is
    /// looked for again the next time it never asks.
    pub(super) fn forget_never_ask(&self, conversation: &ConversationId) {
        self.permits().forget_conversation(conversation);
    }

    /// How many turns hold what **Allow once** lent them: none once every turn has ended.
    #[cfg(test)]
    pub(super) fn lent_turns(&self) -> usize {
        self.permits().lent.len()
    }
}
