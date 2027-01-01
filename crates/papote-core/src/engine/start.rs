//! `papote.call_agent` in mode `start`: a conversation made for the called agent that runs at
//! once, in the background, with the caller's approval level, the agent's own model and effort
//! and the caller's working folder when asked ([`Engine::make_prepared`]); the call returns
//! with its id.
//!
//! **The budget pool.** The turn that starts a conversation (the *root*, a person's turn:
//! never a nested run) and every turn of the conversations it started, transitively, share
//! its cost and step allowance, so no agent gets past the cap by spawning. A turn of a started
//! conversation records the root in [`Turn::pool`], and its allowances are the pool's
//! ceilings: what the pool's total spend (the root's own, nested runs included, plus every
//! turn that draws on it) may reach. Each step compares the total with the ceiling
//! ([`Engine::cap_of`]), so spending in one conversation pauses the others when the pool runs
//! out; **Continue once** on any of them raises that turn's ceiling by a cap's worth
//! ([`Engine::pool_spend_of`]). A turn the person starts in a started conversation draws on no
//! pool: the normal per-turn cap bounds it.
//!
//! **Who may control it.** The conversations the caller started, directly or through its own
//! started ones ([`Engine::started_by`]): see [`super::start_tools`].

use super::call_agent::AgentEnd;
use super::drive::{Run, cap_reached};
use super::start_pool::{pool_cap, running_nested_spend};
use super::{Engine, EngineError};
use crate::call_agent::{self, CallPlan, MAX_DEPTH};
use crate::card::TurnCap;
use crate::conversation::{Conversation, Turn};
use crate::ids::{ConversationId, RunId};
use crate::list_conversations::started_descendants;
use crate::message::{Block, Message};
use serde_json::Value;

/// The longest chain of `started` links followed up from a conversation: a guard against a
/// loop in saved data, never reached by a chain [`MAX_DEPTH`] allows.
const CHAIN_GUARD: usize = 64;

/// The refusal for a start (or a nested run) once the pool has nothing left.
pub(super) const POOL_SPENT: &str = "the budget pool of this turn is spent: nothing was \
started. The cost and steps of the conversations you start, and of the agents you call, count \
against this turn's cap; the person can let the turn go on with Continue once.";

/// Which conversations are known to have started another, so the scans that look for it run
/// once a conversation, not at every step. Kept in memory: a start in this process marks its
/// conversation, and nothing else makes a conversation start one.
#[derive(Debug, Default)]
pub(super) struct StartedCache(std::sync::Mutex<std::collections::HashMap<ConversationId, bool>>);

impl StartedCache {
    fn get(&self, id: &ConversationId) -> Option<bool> {
        self.0
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .get(id)
            .copied()
    }

    fn set(&self, id: &ConversationId, started: bool) {
        self.0
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .insert(id.clone(), started);
    }

    /// Drops what is known of the purged conversation `id`.
    pub(super) fn forget(&self, id: &ConversationId) {
        self.0
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .remove(id);
    }

    /// How many conversations are remembered.
    #[cfg(test)]
    pub(super) fn len(&self) -> usize {
        self.0
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .len()
    }

    /// Records `id` as known, as [`StartedCache::set`] (for the tests).
    #[cfg(test)]
    pub(super) fn note(&self, id: &ConversationId, started: bool) {
        self.set(id, started);
    }
}

/// A budget pool a turn is set to draw on: the root turn and the ceilings its turns pause at.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct PoolDraw {
    /// The turn that leads the pool.
    pub root: RunId,
    /// The total cost, in millionths of a dollar, at which the turns drawing on it pause.
    pub cost_ceiling: u64,
    /// The total number of steps at which they pause.
    pub step_ceiling: u32,
}

impl PoolDraw {
    /// Makes `turn` draw on this pool: its allowances are the pool's ceilings.
    pub(super) fn set_on(&self, turn: &mut Turn) {
        turn.pool = Some(self.root.clone());
        turn.cost_allowance_micros = self.cost_ceiling;
        turn.step_allowance = self.step_ceiling;
    }
}

/// What a pool has spent: the cost and the model calls of every turn that draws on it.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(super) struct PoolSpend {
    pub cost_micros: u64,
    pub steps: u32,
}

impl PoolSpend {
    fn of(turn: &Turn) -> Self {
        Self {
            cost_micros: turn.cap_spent_micros(),
            steps: turn.steps,
        }
    }

    pub(super) fn merge(&mut self, other: Self) {
        self.cost_micros = self.cost_micros.saturating_add(other.cost_micros);
        self.steps = self.steps.saturating_add(other.steps);
    }

    pub(super) fn add(&mut self, turn: &Turn) {
        self.cost_micros = self.cost_micros.saturating_add(turn.cap_spent_micros());
        self.steps = self.steps.saturating_add(turn.steps);
    }
}

/// Whether `spent` has reached `ceiling`; a ceiling of 0 is no cap and is never reached.
pub(super) fn spent_cap<T: PartialOrd + Default>(spent: T, ceiling: T) -> bool {
    ceiling != T::default() && spent >= ceiling
}

/// What a nested run may have in one dimension: `want` (0: no cap of its own) held to what is
/// left under `ceiling` after `spent`; a ceiling of 0 is no cap. `None` when nothing is left.
fn left_of(want: u64, ceiling: u64, spent: u64) -> Option<u64> {
    if ceiling == 0 {
        return Some(want);
    }
    let left = ceiling.saturating_sub(spent);
    match (left, want) {
        (0, _) => None,
        (left, 0) => Some(left),
        (left, want) => Some(left.min(want)),
    }
}

pub(super) fn refused(content: impl Into<String>) -> AgentEnd {
    AgentEnd::Result {
        content: content.into(),
        is_error: true,
    }
}

impl Engine {
    /// `start`: the conversation made and its first turn saved and handed to the server to
    /// drive ([`crate::send_message::TurnStarter`]), on the caller's pool.
    ///
    /// # Errors
    /// Store failures; a call that cannot start (no turn starter, a pool already spent) is a
    /// result that says why, nothing started.
    pub(super) async fn start_conversation(
        &self,
        run: &mut Run,
        plan: &CallPlan,
    ) -> Result<AgentEnd, EngineError> {
        let Some(starter) = self.turn_starter.clone() else {
            return Ok(refused(
                "starting a conversation is not available here: nothing would drive it",
            ));
        };
        let pool = self.pool_of(run).await?;
        // A nested run's spend reaches its caller's turn only when it ends: the pool's total
        // counts it apart while it runs ([`super::start_pool`]).
        let spent = self.pool_spend(&pool.root, Some(&run.turn)).await?;
        if spent_cap(spent.cost_micros, pool.cost_ceiling)
            || spent_cap(u64::from(spent.steps), u64::from(pool.step_ceiling))
        {
            return Ok(refused(POOL_SPENT));
        }
        // One step a start, charged now: parallel calls of one step cannot all pass the check
        // above and overshoot the pool.
        run.turn.steps = run.turn.steps.saturating_add(1);
        self.started.set(&run.conv.id, true);
        let (conv, slug, _) = self.make_prepared(run, plan, true).await?;
        let turn = {
            let _hold = self.hold(&conv.id)?;
            // The caller's task, sent by it: the conversation stays within its tools.
            let by = crate::tool_bound::SentBy::Agent;
            self.start_turn_in(conv.clone(), &plan.task, &[], Some(&pool), by)
                .await?
        };
        starter.start(turn);
        let link = call_agent::prepared_link(&slug, &conv.id);
        Ok(AgentEnd::Result {
            content: call_agent::started_text(&plan.agent, &conv.title, &conv.id, &link),
            is_error: false,
        })
    }

    /// The pool `run`'s turn draws on, or leads: its top turn's (a nested run's cost is
    /// counted in its top turn). The ceilings are that turn's allowances.
    pub(super) async fn pool_of(&self, run: &Run) -> Result<PoolDraw, EngineError> {
        let top = if run.turn.is_nested() {
            self.top_turn(run.turn.clone()).await?
        } else {
            run.turn.clone()
        };
        Ok(PoolDraw {
            root: top.pool.clone().unwrap_or_else(|| top.id.clone()),
            cost_ceiling: top.cost_allowance_micros,
            step_ceiling: top.step_allowance,
        })
    }

    /// The pool a turn started from the `queued` messages alone draws on: that of the turn they
    /// were queued in, when every one came from an agent ([`crate::send_message::from_agent`])
    /// and that turn draws on one. A message the person queued leaves the pool: the turn has
    /// the normal per-turn cap.
    pub(super) async fn queued_pool(
        &self,
        queued: &[Message],
    ) -> Result<Option<PoolDraw>, EngineError> {
        let Some(last) = queued.last() else {
            return Ok(None);
        };
        let agent_only = queued.iter().all(|m| {
            matches!(
                m.blocks.as_slice(),
                [Block::Text { text }] if crate::send_message::from_agent(text)
            )
        });
        if !agent_only {
            return Ok(None);
        }
        let after = self.turn(&last.turn_id).await?;
        Ok(after.pool.as_ref().map(|root| PoolDraw {
            root: root.clone(),
            cost_ceiling: after.cost_allowance_micros,
            step_ceiling: after.step_allowance,
        }))
    }

    /// What the pool led by turn `root` has spent: the root's own, plus every turn drawing on
    /// it in the conversations started from the root's, transitively. `own` is a turn the
    /// caller holds in memory, which stands for the saved turn of the same id.
    pub(super) async fn pool_spend(
        &self,
        root: &RunId,
        own: Option<&Turn>,
    ) -> Result<PoolSpend, EngineError> {
        let root_turn = match own.filter(|t| &t.id == root) {
            Some(t) => t.clone(),
            None => self.turn(root).await?,
        };
        let mut spend = PoolSpend::of(&root_turn);
        // The nested runs of the root's own conversation that have not ended.
        let own_turns = self.ports.store.turns(&root_turn.conversation_id).await?;
        spend.merge(running_nested_spend(&own_turns, root, own));
        let Some(slug) = self
            .conversation(&root_turn.conversation_id)
            .await?
            .workspace
        else {
            return Ok(spend);
        };
        let all = self.ports.store.conversations(&slug).await?;
        for id in started_descendants(&all, &root_turn.conversation_id) {
            let turns = self.ports.store.turns(&id).await?;
            spend.merge(running_nested_spend(&turns, root, own));
            for turn in turns {
                if turn.pool.as_ref() != Some(root) {
                    continue;
                }
                match own.filter(|t| t.id == turn.id) {
                    Some(held) => spend.add(held),
                    None => spend.add(&turn),
                }
            }
        }
        Ok(spend)
    }

    /// What the pool `turn` draws on or leads has spent; `turn` alone for a nested run, whose
    /// cost and steps its caller counts. When the pool's root is gone, what the turns still
    /// drawing on it have spent: the pool stays bounded by its ceilings, never by each turn's
    /// own spend ([`Engine::orphan_spend`]).
    pub(super) async fn pool_spend_of(&self, turn: &Turn) -> Result<PoolSpend, EngineError> {
        if turn.is_nested() {
            return Ok(PoolSpend::of(turn));
        }
        let root = turn.pool.clone().unwrap_or_else(|| turn.id.clone());
        match self.pool_spend(&root, Some(turn)).await {
            Err(EngineError::NotFound { .. }) => self.orphan_spend(&root, turn).await,
            spent => spent,
        }
    }

    /// The pool of the deleted turn `root`: the sum over every turn of the workspace that
    /// draws on it, `turn` (held in memory) standing for its saved self.
    pub(super) async fn orphan_spend(
        &self,
        root: &RunId,
        turn: &Turn,
    ) -> Result<PoolSpend, EngineError> {
        let mut spend = PoolSpend::default();
        let Some(slug) = self.conversation(&turn.conversation_id).await?.workspace else {
            spend.add(turn);
            return Ok(spend);
        };
        // Only a conversation that was started, or the turn's own, holds turns of a pool: the
        // turns of the others are not read, so a step costs what the pool's conversations do,
        // not the whole workspace's history.
        let convs = self.ports.store.conversations(&slug).await?;
        for conv in convs.iter().filter(|c| {
            c.id == turn.conversation_id || c.prepared_by.as_ref().is_some_and(|by| by.started)
        }) {
            for saved in self.ports.store.turns(&conv.id).await? {
                if saved.pool.as_ref() == Some(root) {
                    spend.add(if saved.id == turn.id { turn } else { &saved });
                }
            }
        }
        Ok(spend)
    }

    /// Whether conversation `conv` has started another: asked of the store once, then known.
    pub(super) async fn started_any(&self, conv: &Conversation) -> Result<bool, EngineError> {
        if let Some(known) = self.started.get(&conv.id) {
            return Ok(known);
        }
        let Some(ws) = &conv.workspace else {
            return Ok(false);
        };
        let any = self.ports.store.conversations(ws).await?.iter().any(|c| {
            c.prepared_by
                .as_ref()
                .is_some_and(|by| by.started && by.conversation == conv.id)
        });
        self.started.set(&conv.id, any);
        Ok(any)
    }

    /// The step and cost allowances of a nested run `run` starts: the caller's, or what is left
    /// of the pool when the caller's turn draws on one or leads one. `None` when nothing is.
    pub(super) async fn nested_allowance(
        &self,
        run: &Run,
        steps: u32,
        cost: u64,
    ) -> Result<Option<(u32, u64)>, EngineError> {
        let top = if run.turn.is_nested() {
            self.top_turn(run.turn.clone()).await?
        } else {
            run.turn.clone()
        };
        if top.pool.is_none() && !self.started_any(&run.conv).await? {
            return Ok(Some((steps, cost)));
        }
        let spent = self.pool_spend_of(&top).await?;
        let steps = left_of(
            u64::from(steps),
            u64::from(top.step_allowance),
            u64::from(spent.steps),
        );
        let cost = left_of(cost, top.cost_allowance_micros, spent.cost_micros);
        Ok(match (steps, cost) {
            (Some(steps), Some(cost)) => Some((u32::try_from(steps).unwrap_or(u32::MAX), cost)),
            _ => None,
        })
    }

    /// The cap `run`'s turn has reached, if any: its own (a person's turn against its
    /// allowances), or the pool's, which the turn's spend and that of every turn sharing it add
    /// up to ([`Engine::pool_spend_of`]). A turn that draws on no pool and whose conversation
    /// started nothing has only its own.
    pub(super) async fn cap_of(&self, run: &Run) -> Result<Option<TurnCap>, EngineError> {
        if let Some(cap) = cap_reached(&run.turn) {
            return Ok(Some(cap));
        }
        if run.turn.is_nested() {
            // Held to the ceilings of the pool its top turn shares, if any.
            return Ok(self
                .nested_pool(&run.turn)
                .await?
                .and_then(|(draw, spent)| pool_cap(&spent, &draw)));
        }
        if run.turn.pool.is_none() && !self.started_any(&run.conv).await? {
            return Ok(None);
        }
        let spent = self.pool_spend_of(&run.turn).await?;
        let draw = PoolDraw {
            root: run.turn.id.clone(),
            cost_ceiling: run.turn.cost_allowance_micros,
            step_ceiling: run.turn.step_allowance,
        };
        Ok(pool_cap(&spent, &draw))
    }

    /// Whether `target` was started by conversation `ancestor`, directly or through the
    /// conversations it started: the chain of `prepared_by` links up from `target`, each marked
    /// `started`, reaches `ancestor`. A conversation only prepared (mode `new`) breaks it.
    pub(super) async fn started_by(
        &self,
        ancestor: &ConversationId,
        target: &Conversation,
    ) -> Result<bool, EngineError> {
        let mut cur = target.clone();
        for _ in 0..CHAIN_GUARD {
            let Some(by) = cur.prepared_by.as_ref().filter(|by| by.started) else {
                return Ok(false);
            };
            if &by.conversation == ancestor {
                return Ok(true);
            }
            match self.ports.store.conversation(&by.conversation).await? {
                Some(parent) => cur = parent,
                None => return Ok(false),
            }
        }
        Ok(false)
    }

    /// How many `started` links go up from `conv`: 0 for a conversation nobody started.
    pub(super) async fn start_depth(&self, conv: &Conversation) -> Result<usize, EngineError> {
        let mut cur = conv.clone();
        let mut depth = 0;
        while depth < CHAIN_GUARD {
            let Some(by) = cur.prepared_by.as_ref().filter(|by| by.started) else {
                break;
            };
            depth += 1;
            match self.ports.store.conversation(&by.conversation).await? {
                Some(parent) => cur = parent,
                None => break,
            }
        }
        Ok(depth)
    }

    /// Whether `run`'s agent is served the tools of [`crate::tools::STARTED_ONLY`] for its
    /// started conversations: it may call `papote.call_agent` and its conversation has started
    /// one already.
    pub(super) async fn serves_started_only(
        &self,
        run: &Run,
        filter: &crate::agent_file::ToolFilter,
    ) -> bool {
        if run.conv.workspace.is_none()
            || !filter.allows(call_agent::CALL_AGENT)
            || filter.denies(call_agent::CALL_AGENT)
        {
            return false;
        }
        self.started_any(&run.conv).await.unwrap_or(false)
    }

    /// Whether the call of `name` with `input` is one of [`crate::tools::STARTED_ONLY`] on a
    /// conversation `run` started, which its agent may make though the tool is not offered to
    /// it by name.
    pub(super) async fn started_only_call(&self, run: &Run, name: &str, input: &Value) -> bool {
        if !crate::tools::STARTED_ONLY.contains(&name) {
            return false;
        }
        let filter = run.tool_filter();
        if filter.denies(name) || !self.serves_started_only(run, &filter).await {
            return false;
        }
        let Some(id) = input
            .get("conversation")
            .and_then(Value::as_str)
            .and_then(|id| ConversationId::parse(id).ok())
        else {
            return false;
        };
        self.started_target(run, name, &id).await.is_ok()
    }

    /// Why `run` may not start another conversation: its calls and the conversations above it
    /// that were started already nest [`MAX_DEPTH`] deep.
    pub(super) async fn start_too_deep(&self, run: &Run) -> Result<Option<String>, EngineError> {
        let depth = self
            .start_depth(&run.conv)
            .await?
            .saturating_add(self.depth_of(&run.turn).await?);
        Ok((depth >= MAX_DEPTH).then(|| {
            format!("too deep: calls and started conversations nest at most {MAX_DEPTH} deep")
        }))
    }
}
