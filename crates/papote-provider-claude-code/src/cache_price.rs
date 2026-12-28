//! What Claude Code's cache writes cost. The CLI writes 1-hour cache entries (2 × the input
//! price), where a [`ModelPrice`] of the Anthropic API holds the 5-minute rate (1.25 ×).
//! Its usage JSON splits the writes in `cache_creation.ephemeral_5m_input_tokens` and
//! `ephemeral_1h_input_tokens`; without that split the whole write is a 1-hour one, the CLI's
//! default. The shared price types are left as they are: the 1-hour rate is derived here.

use papote_core::provider::{ModelPrice, Usage};
use serde_json::Value;

/// The 1-hour cache write rate, as a multiple of the input price.
const ONE_HOUR_WRITE: f64 = 2.0;

/// The tokens written to the cache, by lifetime.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct CacheWrites {
    /// Written for 5 minutes (1.25 × input).
    pub five_minutes: u64,
    /// Written for 1 hour (2 × input).
    pub one_hour: u64,
}

impl CacheWrites {
    /// Reads `total` (`cache_creation_input_tokens`) and the 5-minute count of the breakdown
    /// `cache_creation` (`ephemeral_5m_input_tokens`; `Null` when there is none), cut to
    /// `total`. The rest of `total`, all of it without a breakdown, is a 1-hour write.
    pub(crate) fn read(total: u64, breakdown: &Value) -> Self {
        // Whatever is not a 5-minute write is a 1-hour one: the 1-hour count is that rest.
        let five = breakdown["ephemeral_5m_input_tokens"]
            .as_u64()
            .unwrap_or(0)
            .min(total);
        Self {
            five_minutes: five,
            one_hour: total - five,
        }
    }
}

/// `price` with its cache write rate raised to the 1-hour one (never lowered): what the
/// engine prices a streamed call's `cache_write_tokens` at, as Claude Code writes 1 hour.
pub(crate) fn one_hour_price(price: ModelPrice) -> ModelPrice {
    ModelPrice {
        cache_write: price.cache_write.max(price.input * ONE_HOUR_WRITE),
        ..price
    }
}

/// The cost in micro-dollars of `usage` with its cache writes priced apart: `writes.five_minutes`
/// at `price.cache_write`, `writes.one_hour` at twice `price.input`. `usage.cache_write_tokens`
/// is ignored.
pub(crate) fn cost_micros(price: &ModelPrice, usage: &Usage, writes: CacheWrites) -> u64 {
    let five = Usage {
        cache_write_tokens: writes.five_minutes,
        ..*usage
    };
    let hour_rate = ModelPrice {
        input: 0.0,
        output: 0.0,
        cache_read: 0.0,
        cache_write: price.input * ONE_HOUR_WRITE,
    };
    let hour = Usage {
        input_tokens: 0,
        output_tokens: 0,
        cache_read_tokens: 0,
        cache_write_tokens: writes.one_hour,
    };
    price
        .cost_micros(&five)
        .saturating_add(hour_rate.cost_micros(&hour))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    /// $1 the million input, 1.25 for a 5-minute write, as the Anthropic table has it.
    fn price() -> ModelPrice {
        ModelPrice {
            input: 1.0,
            output: 5.0,
            cache_read: 0.1,
            cache_write: 1.25,
        }
    }

    #[test]
    fn a_breakdown_splits_the_writes() {
        let b = json!({"ephemeral_5m_input_tokens": 100, "ephemeral_1h_input_tokens": 900});
        let w = CacheWrites::read(1000, &b);
        assert_eq!((w.five_minutes, w.one_hour), (100, 900));
        // 100 × 1.25 + 900 × 2.
        assert_eq!(cost_micros(&price(), &Usage::default(), w), 1925);
    }

    #[test]
    fn without_a_breakdown_every_write_is_one_hour() {
        let w = CacheWrites::read(1000, &Value::Null);
        assert_eq!((w.five_minutes, w.one_hour), (0, 1000));
        assert_eq!(cost_micros(&price(), &Usage::default(), w), 2000);
    }

    #[test]
    fn what_the_breakdown_leaves_out_is_one_hour() {
        let b = json!({"ephemeral_5m_input_tokens": 100});
        let w = CacheWrites::read(1000, &b);
        assert_eq!((w.five_minutes, w.one_hour), (100, 900));
    }

    #[test]
    fn a_breakdown_over_the_total_is_cut_to_it() {
        let b = json!({"ephemeral_5m_input_tokens": 700, "ephemeral_1h_input_tokens": 700});
        let w = CacheWrites::read(1000, &b);
        assert_eq!((w.five_minutes, w.one_hour), (700, 300));
    }

    #[test]
    fn the_other_tokens_keep_their_rate() {
        let usage = Usage {
            input_tokens: 1000,
            output_tokens: 1000,
            cache_read_tokens: 1000,
            cache_write_tokens: 99,
        };
        // 1000 + 5000 + 100, and no write.
        assert_eq!(cost_micros(&price(), &usage, CacheWrites::default()), 6100);
    }

    /// Three recorded runs on `claude-opus-5-6` (Claude Code 2.1.358, 2026-12): the main
    /// model's tokens (input, output, 1-hour writes, cache reads) and the `costUSD` Claude Code
    /// reported for them, in micro-dollars rounded up.
    const RECORDED: &[(&str, [u64; 4], u64)] = &[
        ("debug-1-b-t5", [8, 4249, 57816, 136_319], 574_804), // $0.5748038
        ("pilot-3-t4-b", [24, 3219, 62314, 708_237], 704_636), // $0.7046354
        ("pilot-2-t1-b", [10, 3712, 30474, 187_060], 355_484), // $0.355484
    ];

    #[test]
    fn the_real_table_prices_recorded_opus_5_6_runs_as_claude_code_did() {
        // The table the server gives this provider (`provider_factory`).
        let table = papote_provider_anthropic::prices();
        let price = one_hour_price(table.price("claude-opus-5-6"));
        for (run, [input, output, written, read], reported) in RECORDED {
            let usage = Usage {
                input_tokens: *input,
                output_tokens: *output,
                cache_read_tokens: *read,
                cache_write_tokens: *written,
            };
            assert_eq!(price.cost_micros(&usage), *reported, "{run}");
        }
    }

    #[test]
    fn the_streamed_price_writes_at_two_times_input() {
        assert_eq!(one_hour_price(price()).cache_write, 2.0);
        let dear = ModelPrice {
            cache_write: 9.0,
            ..price()
        };
        assert_eq!(one_hour_price(dear).cache_write, 9.0);
    }
}
