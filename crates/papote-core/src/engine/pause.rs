//! The per-turn cap reached: the turn pauses on a `budget-paused` card (wiki: Core tools and
//! cards › `budget-paused`) until the person continues once or stops it.

use super::drive::Run;
use super::start_pool::pool_cap;
use super::{Engine, EngineError};
use crate::card::{BudgetPausedData, BudgetScope, CapUnit, CardBody, TurnCap};
use crate::conversation::micros_to_usd;

impl Engine {
    /// Pauses the turn on a `budget-paused` card with `scope: "turn"`.
    pub(super) async fn pause(&self, run: &mut Run, cap: TurnCap) -> Result<(), EngineError> {
        // A turn paused at its cap has ended what it was lent for the turn.
        self.end_turn_lends(run);
        let settings = self.settings_of(&run.conv).await?;
        // What the pool this turn leads or draws on has spent ([`super::start`]); the turn's own
        // when it shares none. A turn drawing on a pool is shown the pool's ceiling. A cap reached
        // is never 0 (no cap) on the turn; when the setting was set to 0 since the turn began,
        // the card shows the turn's own allowance rather than "of 0".
        // A nested run held by its top turn's pool shows the pool's spend and ceiling.
        let shown = if run.turn.is_nested() {
            self.nested_pool(&run.turn)
                .await?
                .filter(|(draw, spent)| pool_cap(spent, draw) == Some(cap))
        } else {
            None
        };
        let pooled = run.turn.pool.is_some() || shown.is_some();
        let (pool, step_ceiling, cost_ceiling) = match &shown {
            Some((draw, spent)) => (*spent, draw.step_ceiling, draw.cost_ceiling),
            None => (
                self.pool_spend_of(&run.turn).await?,
                run.turn.step_allowance,
                run.turn.cost_allowance_micros,
            ),
        };
        // The cost cap is in percent of the plan's window on a turn that runs on a plan: the
        // pool's and the ceiling's micros are then millionths of a percent point.
        let on_plan = run.turn.plan_micros.is_some();
        let (spent, limit, currency) = match cap {
            TurnCap::Steps => (
                f64::from(pool.steps),
                f64::from(if pooled {
                    step_ceiling
                } else {
                    match settings.max_steps_per_turn {
                        0 => run.turn.step_allowance,
                        cap => cap,
                    }
                }),
                None,
            ),
            TurnCap::Cost => (
                micros_to_usd(pool.cost_micros),
                if pooled || settings.max_cost_per_turn == 0.0 {
                    micros_to_usd(cost_ceiling)
                } else {
                    settings.max_cost_per_turn
                },
                (!on_plan).then(|| "USD".to_owned()),
            ),
        };
        let cost = cap == TurnCap::Cost;
        let unit = cost.then_some(if on_plan {
            CapUnit::PlanPercent
        } else {
            CapUnit::Usd
        });
        let measured = (cost && on_plan).then(|| run.turn.plan_mark.is_some());
        // Nobody is there to continue once: the cap ends an automation's run.
        let unit_of = unit.unwrap_or(CapUnit::Usd);
        if run.turn.unattended {
            let reached = cap_words(cap, unit_of, spent, limit);
            return self.fail_unattended(run, reached).await;
        }
        let data = BudgetPausedData {
            scope: BudgetScope::Turn,
            cap: Some(cap),
            name: None,
            spent,
            limit,
            currency,
            unit,
            measured,
            period: None,
        };
        let fallback = cap_reached(cap, unit_of, spent, limit);
        let card = self.new_card(&run.turn, None, CardBody::BudgetPaused(data), fallback);
        self.wait_on(run, card).await
    }
}

/// The card's text where it is not drawn (the bell, an export, a desktop notification): the
/// steps as whole numbers, a cost to the cent.
fn cap_reached(cap: TurnCap, unit: CapUnit, spent: f64, limit: f64) -> String {
    format!("{}. Turn paused.", cap_words(cap, unit, spent, limit))
}

/// Which cap was reached and how far, with no full stop: an unattended run's error. A cost on a
/// plan is in percent of its five-hour window, to a tenth.
fn cap_words(cap: TurnCap, unit: CapUnit, spent: f64, limit: f64) -> String {
    match (cap, unit) {
        (TurnCap::Steps, _) => format!("Turn cap reached: {spent:.0} of {limit:.0} steps"),
        (TurnCap::Cost, CapUnit::Usd) => {
            format!("Turn cap reached: {spent:.2} of {limit:.2} USD")
        }
        (TurnCap::Cost, CapUnit::PlanPercent) => {
            format!("Turn cap reached: {spent:.1} % of {limit:.1} % of the plan's 5-hour window")
        }
    }
}

#[cfg(test)]
mod tests {
    use super::cap_reached;
    use crate::card::{CapUnit, TurnCap};

    #[test]
    fn the_text_counts_steps_whole_and_a_cost_to_the_cent() {
        assert_eq!(
            cap_reached(TurnCap::Cost, CapUnit::Usd, 5.000123, 5.0),
            "Turn cap reached: 5.00 of 5.00 USD. Turn paused."
        );
        assert_eq!(
            cap_reached(TurnCap::Steps, CapUnit::Usd, 100.0, 100.0),
            "Turn cap reached: 100 of 100 steps. Turn paused."
        );
    }

    #[test]
    fn a_cost_on_a_plan_is_a_percent_of_its_five_hour_window() {
        assert_eq!(
            cap_reached(TurnCap::Cost, CapUnit::PlanPercent, 5.04, 5.0),
            "Turn cap reached: 5.0 % of 5.0 % of the plan's 5-hour window. Turn paused."
        );
    }
}
