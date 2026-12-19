//! The budget pool ([`super::start`]) and the nested runs under it: a nested run's spend
//! reaches its caller's turn only when it ends, so while it runs it is counted apart, in the
//! pool of its top turn, and held to that pool's ceilings.

use super::start::{PoolDraw, PoolSpend, spent_cap};
use super::{Engine, EngineError};
use crate::card::{Card, CardBody, TurnCap};
use crate::conversation::{Conversation, Turn, TurnStatus, usd_to_micros};
use crate::ids::RunId;

/// The longest chain of nested callers followed up: a guard against a loop in saved data.
const HOPS: usize = 64;

/// What the pool led by `root` has spent in nested runs not yet ended among `turns` (the turns
/// of one conversation): their spend is in no caller's turn until they end. `own` is a turn the
/// caller holds in memory, which stands for the saved turn of the same id.
pub(super) fn running_nested_spend(turns: &[Turn], root: &RunId, own: Option<&Turn>) -> PoolSpend {
    let held = |t: &Turn| -> Turn {
        match own.filter(|o| o.id == t.id) {
            Some(o) => o.clone(),
            None => t.clone(),
        }
    };
    let mut spend = PoolSpend::default();
    for saved in turns {
        let turn = held(saved);
        if !turn.is_nested() || turn.status != TurnStatus::Running {
            continue;
        }
        let mut cur = turn.clone();
        let mut hops = 0;
        let top = loop {
            let Some(parent) = cur.parent.as_ref().map(|p| p.turn.clone()) else {
                break Some(cur);
            };
            hops += 1;
            match turns.iter().find(|t| t.id == parent) {
                Some(up) if hops <= HOPS => cur = held(up),
                _ => break None,
            }
        };
        if top.is_some_and(|top| &top.id == root || top.pool.as_ref() == Some(root)) {
            spend.add(&turn);
        }
    }
    spend
}

/// The cap a pool's `spent` has reached under the ceilings `draw` names, steps first.
pub(super) fn pool_cap(spent: &PoolSpend, draw: &PoolDraw) -> Option<TurnCap> {
    if spent_cap(spent.steps, draw.step_ceiling) {
        Some(TurnCap::Steps)
    } else if spent_cap(spent.cost_micros, draw.cost_ceiling) {
        Some(TurnCap::Cost)
    } else {
        None
    }
}

impl Engine {
    /// The pool the top turn of nested run `turn` draws on or leads, with what the pool has
    /// spent, the in-progress nested runs (`turn` among them, held in memory) included. `None`
    /// when that top turn shares no pool.
    pub(super) async fn nested_pool(
        &self,
        turn: &Turn,
    ) -> Result<Option<(PoolDraw, PoolSpend)>, EngineError> {
        let top = self.top_turn(turn.clone()).await?;
        let conv = self.conversation(&top.conversation_id).await?;
        if top.pool.is_none() && !self.started_any(&conv).await? {
            return Ok(None);
        }
        let draw = PoolDraw {
            root: top.pool.clone().unwrap_or_else(|| top.id.clone()),
            cost_ceiling: top.cost_allowance_micros,
            step_ceiling: top.step_allowance,
        };
        let spent = match self.pool_spend(&draw.root, Some(turn)).await {
            Err(EngineError::NotFound { .. }) => {
                let mut spent = self.orphan_spend(&draw.root, &top).await?;
                spent.add(turn);
                spent
            }
            spent => spent?,
        };
        Ok(Some((draw, spent)))
    }

    /// **Continue once** on a card of nested run `turn` that the pool's ceiling paused: the
    /// ceiling of the top turn (the last of `callers`) goes up by a cap's worth on what the
    /// pool has spent, as it does for a turn that is not nested.
    pub(super) async fn raise_pool_ceiling(
        &self,
        card: &Card,
        turn: &Turn,
        conv: &Conversation,
        callers: &mut [Turn],
    ) -> Result<(), EngineError> {
        let CardBody::BudgetPaused(data) = &card.body else {
            return Ok(());
        };
        let Some(top) = callers.last_mut() else {
            return Ok(());
        };
        let mut running = turn.clone();
        running.status = TurnStatus::Running;
        let Some((draw, spent)) = self.nested_pool(&running).await? else {
            return Ok(());
        };
        let settings = self.settings_of(conv).await?;
        match data.cap {
            Some(TurnCap::Cost) if spent_cap(spent.cost_micros, draw.cost_ceiling) => {
                let cap = usd_to_micros(settings.max_cost_per_turn);
                top.cost_allowance_micros = match cap {
                    0 => 0,
                    cap => spent.cost_micros.saturating_add(cap),
                };
            }
            Some(TurnCap::Cost) => {}
            _ if spent_cap(spent.steps, draw.step_ceiling) => {
                top.step_allowance = match settings.max_steps_per_turn {
                    0 => 0,
                    cap => spent.steps.saturating_add(cap),
                };
            }
            _ => {}
        }
        Ok(())
    }
}
