//! What Claude Code says its own calls cost: `result.model_usage_since_last_result`,
//! `{ "<model>": { inputTokens, outputTokens, cacheReadInputTokens, cacheCreationInputTokens,
//! cacheCreationEphemeral5mInputTokens, …, costUSD } }`, which covers this process's calls
//! since its previous result (or its start), also after `--resume` (checked on 2.1.358).
//! `total_cost_usd` and `modelUsage` are the whole session's after a resume and are never read
//! for a cost (wiki: Claude Code provider › Cost and usage).

use crate::cache_price::{self, CacheWrites};
use papote_core::provider::{PriceTable, Usage};
use serde_json::Value;

/// What float arithmetic may add to a sum of dollars, in micro-dollars: far under the smallest
/// step a price makes (a hundredth of one), so `0.355484 × 1e6` is not rounded up a micro.
const NOISE: f64 = 1e-4;

/// The cost Claude Code reports for `by_model`, in micro-dollars, rounded up as
/// [`papote_core::provider::ModelPrice::cost_micros`] rounds. `None` when it cannot stand for
/// Papote's estimate: no entry at all, or one whose `costUSD` is not [`usable`].
pub(crate) fn reported(by_model: &Value) -> Option<u64> {
    let models = by_model.as_object().filter(|m| !m.is_empty())?;
    let usd = models.values().map(usable).sum::<Option<f64>>()?;
    usd.is_finite().then(|| micros(usd))
}

/// The cost in micro-dollars of `by_model`: each model's `costUSD` when [`usable`], else its
/// tokens at `prices`; 0 when it is not an object.
pub(crate) fn or_priced(by_model: &Value, prices: &PriceTable) -> u64 {
    let models = by_model.as_object().into_iter().flatten();
    models
        .map(|(model, m)| match usable(m) {
            Some(usd) => micros(usd),
            None => at_prices(model, m, prices),
        })
        .fold(0u64, u64::saturating_add)
}

/// One model's `costUSD`, when it can be trusted: a finite number, not negative, and not 0 for
/// an entry that used tokens (a model Claude Code has no price for).
fn usable(m: &Value) -> Option<f64> {
    let usd = m["costUSD"].as_f64()?;
    let free = usd == 0.0 && TOKENS.iter().any(|k| tokens(m, k) > 0);
    (usd.is_finite() && usd >= 0.0 && !free).then_some(usd)
}

/// The token counts of an entry.
const TOKENS: [&str; 4] = [
    "inputTokens",
    "outputTokens",
    "cacheReadInputTokens",
    "cacheCreationInputTokens",
];

fn tokens(m: &Value, key: &str) -> u64 {
    m[key].as_u64().unwrap_or(0)
}

/// Dollars (finite, not negative) in micro-dollars, rounded up.
fn micros(usd: f64) -> u64 {
    // Saturating cast; costs never approach u64::MAX micros.
    (usd * 1e6 - NOISE).ceil().max(0.0) as u64
}

/// The tokens of `model`'s entry `m` at `prices`.
fn at_prices(model: &str, m: &Value, prices: &PriceTable) -> u64 {
    let usage = Usage {
        input_tokens: tokens(m, "inputTokens"),
        output_tokens: tokens(m, "outputTokens"),
        cache_read_tokens: tokens(m, "cacheReadInputTokens"),
        cache_write_tokens: 0,
    };
    // The 5-minute writes cost 1.25 × input, the 1-hour ones (and all, without the
    // breakdown) 2 ×.
    let writes = CacheWrites::read(
        tokens(m, "cacheCreationInputTokens"),
        &serde_json::json!({
            "ephemeral_5m_input_tokens": m["cacheCreationEphemeral5mInputTokens"],
        }),
    );
    cache_price::cost_micros(&prices.price(model), &usage, writes)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn opus(cost: Value) -> Value {
        json!({ "claude-opus-5-6": { "inputTokens": 8, "outputTokens": 4249, "costUSD": cost } })
    }

    #[test]
    fn the_reported_dollars_are_rounded_up_to_micros_without_float_noise() {
        assert_eq!(reported(&opus(json!(0.5748038))), Some(574_804));
        assert_eq!(reported(&opus(json!(0.7046354))), Some(704_636));
        // A whole number of micros stays it, whichever side of it the float falls.
        assert_eq!(reported(&opus(json!(0.355484))), Some(355_484));
        assert_eq!(
            reported(&opus(json!(0.355_483_999_999_999_9))),
            Some(355_484)
        );
        assert_eq!(reported(&opus(json!(0.1 + 0.2))), Some(300_000));
        assert_eq!(reported(&opus(json!(0.000_000_1))), Some(1));
    }

    #[test]
    fn every_model_of_the_result_is_summed() {
        let both = json!({
            "claude-opus-5-6": { "outputTokens": 4249, "costUSD": 0.5748038 },
            "claude-haiku-5-5": { "inputTokens": 2, "costUSD": 0.0002284 },
            "idle": { "inputTokens": 0, "costUSD": 0 },
        });
        assert_eq!(reported(&both), Some(575_033));
    }

    #[test]
    fn a_cost_that_cannot_be_trusted_is_none() {
        for by_model in [
            Value::Null,
            json!({}),
            json!("0.5"),
            json!({ "claude-opus-5-6": { "outputTokens": 4249 } }),
            opus(json!("0.5")),
            opus(json!(-0.5)),
            opus(json!(0)),
            // One model without a cost leaves the whole figure short.
            json!({ "a": { "outputTokens": 9, "costUSD": 0.5 }, "b": { "outputTokens": 9 } }),
        ] {
            assert_eq!(reported(&by_model), None, "{by_model}");
        }
        let huge = json!({ "a": { "costUSD": f64::MAX }, "b": { "costUSD": f64::MAX } });
        assert_eq!(reported(&huge), None, "a sum that is not finite");
    }
}
