//! A rough count of the tokens of what is sent or received, for the calls whose service has not
//! (yet) said: one token for four characters, as a rule of thumb for English and code. A stopped
//! call is charged at least this, and a service that reports no usage at all is not free.

use serde_json::Value;

/// What an image is counted as, whatever the size of its data URL: a base64 image would
/// otherwise count as hundreds of thousands of tokens.
const IMAGE_TOKENS: u64 = 1_000;

/// Tokens of `chars` characters.
pub(crate) fn tokens_of_chars(chars: usize) -> u64 {
    u64::try_from(chars.div_ceil(4)).unwrap_or(u64::MAX)
}

/// The input tokens of a request body: every string in it (and every key, for the JSON's own
/// weight), an image data URL counting as [`IMAGE_TOKENS`].
pub(crate) fn input_tokens(body: &Value) -> u64 {
    let mut chars = 0usize;
    let mut images = 0u64;
    let mut pending = vec![body];
    while let Some(value) = pending.pop() {
        match value {
            Value::String(s) if s.starts_with("data:") => images += 1,
            Value::String(s) => chars = chars.saturating_add(s.chars().count()),
            Value::Array(items) => pending.extend(items),
            Value::Object(map) => {
                for (key, item) in map {
                    chars = chars.saturating_add(key.chars().count());
                    pending.push(item);
                }
            }
            _ => {}
        }
    }
    tokens_of_chars(chars).saturating_add(images.saturating_mul(IMAGE_TOKENS))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn four_characters_make_a_token_rounded_up() {
        assert_eq!(tokens_of_chars(0), 0);
        assert_eq!(tokens_of_chars(1), 1);
        assert_eq!(tokens_of_chars(4), 1);
        assert_eq!(tokens_of_chars(5), 2);
    }

    #[test]
    fn a_body_counts_its_strings_and_keys_and_an_image_as_a_flat_rate() {
        // `text` (4) + `hello world!` (12) = 16 characters.
        let text = json!({ "text": "hello world!" });
        assert_eq!(input_tokens(&text), 4);
        let huge = "x".repeat(2_000_000);
        let image = json!({ "u": [format!("data:image/png;base64,{huge}")] });
        assert_eq!(input_tokens(&image), 1 + IMAGE_TOKENS);
        assert_eq!(input_tokens(&json!(null)), 0);
    }
}
