//! What differs from one OpenAI-compatible service to the next: its address, its key, the
//! headers it wants, and the optional fields it accepts.

use std::collections::BTreeMap;
use std::time::Duration;

/// Where and how to call one service. Built by the provider of that service (its `base_url`,
/// the key it read, the words that say how to set the key), then given to
/// [`crate::CompatNetwork::new`] and [`crate::CompatPresentation::new`].
#[derive(Clone)]
pub struct CompatConfig {
    /// The API root, chat-completions and models paths below it: `https://api.example.com/v1`
    /// in production, a local server in tests. A trailing `/` is ignored.
    pub base_url: String,
    /// The key, sent as `Authorization: Bearer <key>`. `None` (or blank) makes every call fail
    /// with `authentication` before anything is sent, unless `key_required` is off.
    pub api_key: Option<String>,
    /// Whether a call needs a key. `true` by default. `false` (a local server such as Ollama)
    /// makes a call with no key go out with no `Authorization` header; a key still set is
    /// sent.
    pub key_required: bool,
    /// Headers added to every call (an organization or project id, a client name). Checked
    /// when the network is built: a name or value HTTP refuses fails there. Never printed
    /// by `Debug`, as a value may be a secret.
    pub extra_headers: BTreeMap<String, String>,
    /// Sends `stream_options: {include_usage: true}`, which makes the service add a last chunk
    /// with the call's token counts. On by default; turn it off for a service that refuses
    /// fields it does not know (the call then reports no usage).
    pub include_usage: bool,
    /// Sends every tool-call id as nine ASCII letters and digits (Mistral refuses others),
    /// mapping the ids other providers made to stable ones: the same id always becomes the same
    /// nine characters, so a call and its result still match. Off by default.
    pub short_tool_ids: bool,
    /// The body field carrying the output cap: `max_tokens` by default; some services want
    /// `max_completion_tokens` for some models.
    pub max_tokens_field: String,
    /// The `reasoning_effort` word sent for each of Papote's efforts, in the order low, medium,
    /// high, max. `None` by default: the effort is never sent, as most services refuse the
    /// field. The engine gives a request an effort only for a model whose option takes one.
    pub reasoning_efforts: Option<[&'static str; 4]>,
    /// The error text when no key is set, naming where the person sets it (`no API key: set
    /// EXAMPLE_API_KEY before starting Papote`).
    pub missing_key_message: String,
    /// Retries on server errors, before the stream starts.
    pub max_retries: u32,
    /// First wait between retries; doubled each time.
    pub first_backoff: Duration,
}

impl CompatConfig {
    /// A config with the defaults: usage asked for, `max_tokens`, no effort sent, two retries a
    /// second apart, no extra header.
    pub fn new(base_url: impl Into<String>, api_key: Option<String>) -> Self {
        Self {
            base_url: base_url.into(),
            api_key,
            key_required: true,
            extra_headers: BTreeMap::new(),
            include_usage: true,
            short_tool_ids: false,
            max_tokens_field: "max_tokens".to_owned(),
            reasoning_efforts: None,
            missing_key_message: "no API key is set for this provider".to_owned(),
            max_retries: 2,
            first_backoff: Duration::from_secs(1),
        }
    }

    /// The key, when one is set and not blank.
    pub fn key(&self) -> Option<&str> {
        self.api_key.as_deref().filter(|k| !k.trim().is_empty())
    }

    /// `{base_url}/{path}`, with one `/` between them whatever `base_url` ends with.
    pub(crate) fn url(&self, path: &str) -> String {
        format!("{}/{path}", self.base_url.trim_end_matches('/'))
    }
}

impl std::fmt::Debug for CompatConfig {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        // Never print the key, nor a header's value.
        f.debug_struct("CompatConfig")
            .field("base_url", &self.base_url)
            .field("api_key", &self.api_key.as_ref().map(|_| "[set]"))
            .field(
                "extra_headers",
                &self.extra_headers.keys().collect::<Vec<_>>(),
            )
            .field("key_required", &self.key_required)
            .field("include_usage", &self.include_usage)
            .field("short_tool_ids", &self.short_tool_ids)
            .field("max_tokens_field", &self.max_tokens_field)
            .field("reasoning_efforts", &self.reasoning_efforts)
            .field("max_retries", &self.max_retries)
            .finish()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn debug_hides_the_key_and_header_values() {
        let mut config = CompatConfig::new("https://x.test/v1/", Some("sk-secret".into()));
        config
            .extra_headers
            .insert("x-org".into(), "org-secret".into());
        let text = format!("{config:?}");
        assert!(
            !text.contains("sk-secret") && !text.contains("org-secret"),
            "{text}"
        );
        assert!(text.contains("x-org"));
        assert_eq!(config.url("models"), "https://x.test/v1/models");
    }

    #[test]
    fn a_key_is_required_unless_the_config_says_otherwise() {
        assert!(CompatConfig::new("u", None).key_required);
    }

    #[test]
    fn a_blank_key_is_no_key() {
        assert_eq!(CompatConfig::new("u", Some("  ".into())).key(), None);
        assert_eq!(CompatConfig::new("u", None).key(), None);
        assert_eq!(CompatConfig::new("u", Some("k".into())).key(), Some("k"));
    }
}
