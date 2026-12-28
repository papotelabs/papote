//! What the Anthropic models cost, beyond Papote's own list ([`crate::models::BUILTIN`], whose
//! prices it carries): the other models `GET /v1/models` may list or Claude Code may run (the
//! Haiku, Sonnet, Opus and Fable families, current and older), by their ids and dated ids, so
//! each is charged and capped at its own rate. A model in neither is priced at [`dearest`] of
//! all: the per-turn cost cap never undercounts an unknown one.
//!
//! US dollars per million tokens. Cache writes are 5-minute writes, 1.25 × input (the
//! presentation's `cache_control` asks for no longer TTL); cache reads as each model's page
//! says. Sources: Anthropic's pricing page (platform.claude.com/docs/en/about-claude/pricing),
//! read 2026-12-27 for the 5.x families and Opus 4.7 and 4.8, their ids from its model
//! deprecations page, and earlier for the 4.x and 3.x ones; Haiku 5.5 from the `costUSD`
//! Claude Code reported for it on 2026-11-18 (the fixtures of `papote-provider-claude-code`:
//! $0.10 in, $0.50 out, reads $0.01).

use papote_core::provider::ModelPrice;

/// `input`, `output` and `cache_read` per million tokens; writes at 1.25 × `input`.
const fn rate(input: f64, output: f64, cache_read: f64) -> ModelPrice {
    ModelPrice {
        input,
        output,
        cache_read,
        cache_write: input * 1.25,
    }
}

const FABLE_5_1: ModelPrice = rate(10.0, 50.0, 0.25);
const FABLE_5: ModelPrice = rate(10.0, 50.0, 1.00);
const OPUS_5_6: ModelPrice = rate(4.0, 20.0, 0.20);
const SONNET_5_6: ModelPrice = rate(2.0, 10.0, 0.10);
const SONNET_5: ModelPrice = rate(2.0, 10.0, 0.20);
const HAIKU_5_5: ModelPrice = rate(0.10, 0.50, 0.01);
/// Opus 4.5 to 5 share it.
const OPUS_4_5: ModelPrice = rate(5.0, 25.0, 0.50);
const OPUS_4: ModelPrice = rate(15.0, 75.0, 1.50);
const SONNET_4: ModelPrice = rate(3.0, 15.0, 0.30);
const HAIKU_4_5: ModelPrice = rate(1.0, 5.0, 0.10);
const HAIKU_3_5: ModelPrice = rate(0.80, 4.0, 0.08);
const HAIKU_3: ModelPrice = rate(0.25, 1.25, 0.03);

/// The models priced beyond [`crate::models::BUILTIN`], by every id the API or Claude Code
/// names them with.
pub const OTHERS: &[(&str, ModelPrice)] = &[
    ("claude-fable-5-1", FABLE_5_1),
    ("claude-fable-5", FABLE_5),
    ("claude-opus-5-6", OPUS_5_6),
    ("claude-opus-5", OPUS_4_5),
    ("claude-sonnet-5-6", SONNET_5_6),
    ("claude-sonnet-5", SONNET_5),
    ("claude-haiku-5-5", HAIKU_5_5),
    ("claude-opus-4-8", OPUS_4_5),
    ("claude-opus-4-7", OPUS_4_5),
    ("claude-opus-4-6", OPUS_4_5),
    ("claude-opus-4-5", OPUS_4_5),
    ("claude-opus-4-5-20251101", OPUS_4_5),
    ("claude-opus-4-1", OPUS_4),
    ("claude-opus-4-1-20250805", OPUS_4),
    ("claude-opus-4-0", OPUS_4),
    ("claude-opus-4-20250514", OPUS_4),
    ("claude-sonnet-4-6", SONNET_4),
    ("claude-sonnet-4-5", SONNET_4),
    ("claude-sonnet-4-5-20250929", SONNET_4),
    ("claude-sonnet-4-0", SONNET_4),
    ("claude-sonnet-4-20250514", SONNET_4),
    ("claude-3-7-sonnet-20250219", SONNET_4),
    ("claude-haiku-4-5", HAIKU_4_5),
    ("claude-haiku-4-5-20251001", HAIKU_4_5),
    ("claude-3-5-haiku-20241022", HAIKU_3_5),
    ("claude-3-5-haiku-latest", HAIKU_3_5),
    ("claude-3-haiku-20240307", HAIKU_3),
];

/// Each rate the highest any of `prices` has: what an unknown model is charged, so a cap
/// never undercounts it whichever known model it turns out to be like.
pub fn dearest(prices: impl IntoIterator<Item = ModelPrice>) -> ModelPrice {
    prices.into_iter().fold(
        ModelPrice {
            input: 0.0,
            output: 0.0,
            cache_read: 0.0,
            cache_write: 0.0,
        },
        |a, b| ModelPrice {
            input: a.input.max(b.input),
            output: a.output.max(b.output),
            cache_read: a.cache_read.max(b.cache_read),
            cache_write: a.cache_write.max(b.cache_write),
        },
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::BUILTIN;
    use papote_core::provider::Usage;

    fn usage(input: u64, output: u64, cache_read: u64, cache_write: u64) -> Usage {
        Usage {
            input_tokens: input,
            output_tokens: output,
            cache_read_tokens: cache_read,
            cache_write_tokens: cache_write,
        }
    }

    #[test]
    fn haiku_5_5_costs_what_claude_code_reported_for_it() {
        // Its writes last an hour (2 × input, $0.20), which this provider never asks for: the
        // reported cost less those writes is the rest, priced here to the micro-dollar.
        // fixtures/budget.jsonl: 2 in, 72 out, 2,319 read; $181.39 µ less 610 × $0.20 µ.
        assert_eq!(HAIKU_5_5.cost_micros(&usage(2, 72, 2319, 0)), 60);
        // fixtures/tools.jsonl: 4 in, 243 out, 1,140 read; $411.9 µ less 1,393 × $0.20 µ.
        assert_eq!(HAIKU_5_5.cost_micros(&usage(4, 243, 1140, 0)), 134);
        // A 5-minute write at 1.25 × input.
        assert!((HAIKU_5_5.cache_write - 0.125).abs() < 1e-12);
    }

    #[test]
    fn the_models_published_since_are_priced_and_an_unknown_one_gets_the_dearest() {
        let table = crate::prices();
        // Input, output and cache reads, as published; 5-minute writes at 1.25 × input.
        for (id, input, output, cache_read) in [
            ("claude-opus-5-6", 4.0, 20.0, 0.20),
            ("claude-sonnet-5-6", 2.0, 10.0, 0.10),
            ("claude-opus-5", 5.0, 25.0, 0.50),
            ("claude-opus-4-8", 5.0, 25.0, 0.50),
            ("claude-opus-4-7", 5.0, 25.0, 0.50),
            ("claude-sonnet-5", 2.0, 10.0, 0.20),
            ("claude-fable-5-1", 10.0, 50.0, 0.25),
            ("claude-fable-5", 10.0, 50.0, 1.00),
        ] {
            let cache_write = input * 1.25;
            let published = ModelPrice {
                input,
                output,
                cache_read,
                cache_write,
            };
            assert_eq!(table.price(id), published, "{id}");
        }
        let unknown = table.price("claude-mystery-9");
        assert_eq!(unknown, table.fallback);
        assert_eq!((unknown.input, unknown.output), (15.0, 75.0));
        assert_eq!((unknown.cache_read, unknown.cache_write), (1.5, 18.75));
    }

    #[test]
    fn no_id_is_priced_twice_and_none_repeats_the_builtin_list() {
        let mut ids: Vec<&str> = OTHERS.iter().map(|(id, _)| *id).collect();
        ids.extend(BUILTIN.iter().map(|b| b.id));
        let count = ids.len();
        ids.sort_unstable();
        ids.dedup();
        assert_eq!(ids.len(), count);
    }

    #[test]
    fn the_dearest_takes_each_rate_from_whichever_model_charges_most() {
        let all = OTHERS
            .iter()
            .map(|(_, p)| *p)
            .chain(BUILTIN.iter().map(|b| b.price));
        let top = dearest(all);
        assert_eq!((top.input, top.output), (15.0, 75.0), "Opus 4 and 4.1");
        assert_eq!(top.cache_read, 1.5);
        assert_eq!(top.cache_write, 18.75);
        for (_, p) in OTHERS {
            assert!(p.input <= top.input && p.output <= top.output);
            assert!(p.cache_read <= top.cache_read && p.cache_write <= top.cache_write);
        }
    }
}
