//! The context size sent as `options.num_ctx`, and the rough token counts it is chosen from.
//!
//! Left unset, Ollama picks its own default (4,096 tokens on a 16 GB GPU) and silently drops
//! the start of a longer prompt; an answer that outgrows the size makes it drop half the
//! context to go on. So every call names a size that holds its prompt and its whole output cap.
//!
//! Policy: Ollama loads a model for one size, and a call with another `num_ctx` reloads it
//! (seconds, and the prompt cache is lost). So the size moves in coarse steps (powers of two
//! from [`SMALLEST`]) and never shrinks for a model while the provider lives: the largest size
//! sent, raised further by the exact prompt counts Ollama reports, is the floor of every later
//! call of that model. A conversation's normal growth crosses a step now and then; a side call
//! (a title, a compaction) with a small prompt takes the floor its model already has, so it
//! does not reload it. The steps stop at the model's own maximum (`/api/show`), sent as is when
//! it is not a power of two.

use serde_json::Value;

/// The smallest size sent: a short conversation with Papote's output cap fits, and the first
/// steps are not each a reload.
pub(crate) const SMALLEST: u64 = 8192;

/// What an image is counted as, whatever the size of its base64.
const IMAGE_TOKENS: u64 = 1_000;

/// The `num_ctx` for a call needing `needed` tokens (prompt and output cap) of a model whose
/// floor is `floor` (0 for none) and whose maximum is `max` (`None` when Ollama does not say):
/// the smallest step holding both `needed` and `floor`, at most `max`.
pub(crate) fn num_ctx(needed: u64, floor: u64, max: Option<u64>) -> u64 {
    let wanted = needed.max(floor);
    let mut step = SMALLEST;
    while step < wanted {
        step = step.saturating_mul(2);
    }
    match max {
        Some(max) => step.min(max),
        None => step,
    }
}

/// The size of a request body, counted on its text: every string (and every key, for the
/// JSON's own weight), an image (a string of an `images` list) at a flat rate.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Size {
    chars: usize,
    images: u64,
}

impl Size {
    /// The size of `body`.
    pub(crate) fn of(body: &Value) -> Self {
        let mut size = Self {
            chars: 0,
            images: 0,
        };
        let mut pending = vec![body];
        while let Some(value) = pending.pop() {
            match value {
                Value::String(s) => size.chars = size.chars.saturating_add(s.chars().count()),
                Value::Array(items) => pending.extend(items),
                Value::Object(map) => {
                    for (key, item) in map {
                        size.chars = size.chars.saturating_add(key.chars().count());
                        match (key.as_str(), item) {
                            ("images", Value::Array(images)) => {
                                size.images = size.images.saturating_add(images.len() as u64);
                            }
                            _ => pending.push(item),
                        }
                    }
                }
                _ => {}
            }
        }
        size
    }

    fn tokens(&self, chars_per_token: usize, per_image: u64) -> u64 {
        let text = u64::try_from(self.chars.div_ceil(chars_per_token)).unwrap_or(u64::MAX);
        text.saturating_add(self.images.saturating_mul(per_image))
    }

    /// The tokens to size the context for: three characters a token, more than English or
    /// code usually take (Papote's prompt measured 3.2), so the step is seldom too small.
    pub(crate) fn sized(&self) -> u64 {
        self.tokens(3, IMAGE_TOKENS)
    }

    /// The fewest tokens the body can be: five characters a token, images not counted. Over
    /// the model's maximum, the call is refused before it is sent; under it, Ollama counts.
    pub(crate) fn least(&self) -> u64 {
        self.tokens(5, 0)
    }

    /// The usual rule of thumb, four characters a token: the input charged to a call stopped
    /// before Ollama reports its counts.
    pub(crate) fn usual(&self) -> u64 {
        self.tokens(4, IMAGE_TOKENS)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn the_size_is_the_smallest_power_of_two_step_that_holds_the_call() {
        assert_eq!(num_ctx(0, 0, None), SMALLEST);
        assert_eq!(num_ctx(8192, 0, None), 8192);
        assert_eq!(num_ctx(8193, 0, None), 16_384);
        // Papote's prompt (about 46,500 tokens) and its output cap (8,192).
        assert_eq!(num_ctx(46_500 + 8192, 0, None), 65_536);
        assert_eq!(
            num_ctx(300_000, 0, None),
            524_288,
            "no maximum known: no cap"
        );
    }

    #[test]
    fn the_size_never_shrinks_below_the_floor_so_a_small_call_does_not_reload() {
        // A title's small prompt after a long turn keeps the turn's size.
        assert_eq!(num_ctx(300, 65_536, Some(262_144)), 65_536);
        // Growth within the step keeps it too; past it, the next step.
        assert_eq!(num_ctx(60_000, 65_536, Some(262_144)), 65_536);
        assert_eq!(num_ctx(70_000, 65_536, Some(262_144)), 131_072);
    }

    #[test]
    fn the_size_stops_at_the_model_s_maximum() {
        assert_eq!(num_ctx(200_000, 0, Some(262_144)), 262_144);
        // A maximum that is not a power of two is sent as is.
        assert_eq!(num_ctx(100_000, 0, Some(128_000)), 128_000);
        assert_eq!(
            num_ctx(100, 0, Some(2048)),
            2048,
            "a model smaller than a step"
        );
        assert_eq!(
            num_ctx(100, 128_000, Some(128_000)),
            128_000,
            "a floor at the maximum"
        );
    }

    #[test]
    fn a_body_counts_its_text_and_keys_and_an_image_at_a_flat_rate() {
        // `text` (4) + `hello world!` (12) = 16 characters.
        let text = json!({ "text": "hello world!" });
        let size = Size::of(&text);
        assert_eq!((size.least(), size.usual(), size.sized()), (4, 4, 6));
        let huge = "x".repeat(2_000_000);
        let image = json!({ "images": [huge] });
        let size = Size::of(&image);
        // `images` (6) only: the base64 is not read as text.
        assert_eq!(size.usual(), 2 + IMAGE_TOKENS);
        assert_eq!(size.least(), 2, "images are not counted in the least");
        assert_eq!(Size::of(&json!(null)).sized(), 0);
    }
}
