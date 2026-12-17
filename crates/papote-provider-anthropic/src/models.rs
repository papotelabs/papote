//! The models offered: those `GET /v1/models` lists for the key, kept in a [`Catalog`] and
//! refreshed in the background, with Papote's own list ([`BUILTIN`]) until the first answer
//! and whenever the API cannot be asked (no key, offline).
//!
//! What each model can do comes from the answer's `capabilities` when it has them (effort,
//! image input, adaptive thinking); a model the answer says nothing of keeps what [`BUILTIN`]
//! knows of it, and an unknown one is taken to read images (every Claude model does) but to
//! take no effort and no adaptive thinking, which it could refuse and fail every turn.

use papote_core::choice::ModelOption;
use papote_core::provider::{ModelPrice, ProviderError, ProviderErrorKind};
use serde_json::Value;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{PoisonError, RwLock};
use std::time::{Duration, Instant};

const fn price(input: f64, output: f64, cache_read_share: f64) -> ModelPrice {
    ModelPrice {
        input,
        output,
        cache_read: input * cache_read_share,
        cache_write: input * 1.25,
    }
}

/// A model Papote knows without asking: id, display name, price in US dollars per million
/// tokens, and whether it thinks adaptively.
pub struct Builtin {
    /// Its id.
    pub id: &'static str,
    /// Its display name.
    pub label: &'static str,
    /// Its price.
    pub price: ModelPrice,
    /// Takes `thinking: {type: "adaptive"}`.
    pub adaptive_thinking: bool,
}

/// Papote's list (platform.claude.com, checked 2026-11): every one takes an effort (`low` to
/// `max`), reads images and thinks adaptively. The other models' prices are in
/// [`crate::prices::OTHERS`].
pub const BUILTIN: &[Builtin] = &[
    Builtin {
        id: "claude-fable-5-2",
        label: "Fable 5.2",
        price: price(8.0, 40.0, 0.025),
        adaptive_thinking: true,
    },
    Builtin {
        id: "claude-opus-5-5",
        label: "Opus 5.5",
        price: price(4.0, 20.0, 0.05),
        adaptive_thinking: true,
    },
    Builtin {
        id: "claude-sonnet-5-5",
        label: "Sonnet 5.5",
        price: price(2.0, 10.0, 0.05),
        adaptive_thinking: true,
    },
];

/// A model as offered, with what the request needs to know of it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ModelInfo {
    /// What the chip shows.
    pub option: ModelOption,
    /// Whether to ask it to think (`thinking: {type: "adaptive"}`).
    pub adaptive_thinking: bool,
}

fn builtin(id: &str) -> Option<&'static Builtin> {
    BUILTIN.iter().find(|b| b.id == id)
}

fn builtin_info(b: &Builtin) -> ModelInfo {
    ModelInfo {
        option: ModelOption {
            id: b.id.to_owned(),
            label: b.label.to_owned(),
            takes_effort: true,
            takes_images: true,
            default_effort: Some(crate::default_effort(b.id)),
        },
        adaptive_thinking: b.adaptive_thinking,
    }
}

/// One page of `GET /v1/models`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Page {
    /// Its models, in the API's order (newest first).
    pub models: Vec<ModelInfo>,
    /// The `after_id` of the next page, when there is one.
    pub next: Option<String>,
}

/// `{"data":[{"id","display_name","capabilities"?},…],"has_more","last_id"}` read; entries
/// without an id are skipped.
pub fn parse_page(body: &Value) -> Result<Page, ProviderError> {
    let data = body.get("data").and_then(Value::as_array).ok_or_else(|| {
        ProviderError::new(
            ProviderErrorKind::Other,
            "the model list is not the shape the Models API documents",
        )
    })?;
    let models = data.iter().filter_map(model_of).collect();
    let more = body.get("has_more").and_then(Value::as_bool) == Some(true);
    let next = more
        .then(|| body.get("last_id").and_then(Value::as_str))
        .flatten()
        .map(str::to_owned);
    Ok(Page { models, next })
}

fn model_of(entry: &Value) -> Option<ModelInfo> {
    let id = entry.get("id")?.as_str()?.trim();
    if id.is_empty() {
        return None;
    }
    let known = builtin(id);
    let label = entry
        .get("display_name")
        .and_then(Value::as_str)
        .filter(|s| !s.trim().is_empty())
        .map(str::to_owned)
        .or_else(|| known.map(|b| b.label.to_owned()))
        .unwrap_or_else(|| id.to_owned());
    let caps = entry.get("capabilities");
    let supported = |path: &str| caps.and_then(|c| c.pointer(path)).and_then(Value::as_bool);
    let takes_effort = supported("/effort/supported").unwrap_or(known.is_some());
    Some(ModelInfo {
        option: ModelOption {
            id: id.to_owned(),
            label,
            takes_effort,
            takes_images: supported("/image_input/supported").unwrap_or(true),
            default_effort: takes_effort.then(|| crate::default_effort(id)),
        },
        adaptive_thinking: supported("/thinking/types/adaptive/supported")
            .unwrap_or_else(|| known.is_some_and(|b| b.adaptive_thinking)),
    })
}

/// How long a list the API gave is kept before it is asked again.
pub const FRESH_FOR: Duration = Duration::from_secs(60 * 60);

/// How long after a failed ask (no key yet, offline) it is tried again.
pub const RETRY_AFTER_FAILURE: Duration = Duration::from_secs(5 * 60);

#[derive(Default)]
struct State {
    listed: Option<Vec<ModelInfo>>,
    /// When the API was last asked, and whether it answered.
    asked: Option<(Instant, bool)>,
}

/// The models offered now. Shared by the provider (the chip) and the presentation (which
/// model thinks); refreshed by one ask at a time.
#[derive(Default)]
pub struct Catalog {
    state: RwLock<State>,
    asking: AtomicBool,
}

impl Catalog {
    fn read<T>(&self, f: impl FnOnce(&State) -> T) -> T {
        f(&self.state.read().unwrap_or_else(PoisonError::into_inner))
    }

    /// The models offered: the API's list once it answered, else [`BUILTIN`].
    pub fn models(&self) -> Vec<ModelInfo> {
        self.read(|s| s.listed.clone())
            .unwrap_or_else(|| BUILTIN.iter().map(builtin_info).collect())
    }

    /// Whether `model` is asked to think adaptively.
    pub fn adaptive_thinking(&self, model: &str) -> bool {
        let listed = self.read(|s| {
            s.listed
                .as_ref()
                .and_then(|l| l.iter().find(|m| m.option.id == model))
                .map(|m| m.adaptive_thinking)
        });
        listed.unwrap_or_else(|| builtin(model).is_some_and(|b| b.adaptive_thinking))
    }

    /// Whether the list is due to be asked for at `now`, and no ask is under way.
    pub fn stale(&self, now: Instant) -> bool {
        if self.asking.load(Ordering::Acquire) {
            return false;
        }
        self.read(|s| match s.asked {
            None => true,
            Some((at, true)) => now.saturating_duration_since(at) >= FRESH_FOR,
            Some((at, false)) => now.saturating_duration_since(at) >= RETRY_AFTER_FAILURE,
        })
    }

    /// Takes the right to ask; `false` when another ask is under way.
    pub fn begin(&self) -> bool {
        self.asking
            .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
            .is_ok()
    }

    /// Ends the ask begun: a list replaces the one offered (an empty one is ignored: a key
    /// with no model is more likely a fault than the truth), an error keeps it.
    pub fn end(&self, now: Instant, answer: &Result<Vec<ModelInfo>, ProviderError>) {
        {
            let mut s = self.state.write().unwrap_or_else(PoisonError::into_inner);
            match answer {
                Ok(models) if !models.is_empty() => {
                    s.listed = Some(models.clone());
                    s.asked = Some((now, true));
                }
                _ => s.asked = Some((now, false)),
            }
        }
        self.asking.store(false, Ordering::Release);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn a_page_reads_names_capabilities_and_the_next_cursor() {
        let page = parse_page(&json!({
            "data": [
                { "type": "model", "id": "claude-haiku-5-0", "display_name": "Haiku 5",
                  "capabilities": {
                      "effort": { "supported": false },
                      "image_input": { "supported": true },
                      "thinking": { "supported": true, "types": { "adaptive": { "supported": false } } }
                  } },
                { "type": "model", "id": "claude-opus-5-5", "display_name": "Claude Opus 5.5" },
                { "type": "model", "id": "claude-mystery-1" },
                { "type": "model", "display_name": "no id" },
            ],
            "has_more": true, "first_id": "claude-haiku-5-0", "last_id": "claude-mystery-1",
        }))
        .unwrap();
        assert_eq!(page.next.as_deref(), Some("claude-mystery-1"));
        fn row(m: &ModelInfo) -> (&str, &str, bool, bool, bool) {
            (
                m.option.id.as_str(),
                m.option.label.as_str(),
                m.option.takes_effort,
                m.option.takes_images,
                m.adaptive_thinking,
            )
        }
        let rows: Vec<_> = page.models.iter().map(row).collect();
        assert_eq!(
            rows,
            [
                ("claude-haiku-5-0", "Haiku 5", false, true, false),
                // No capabilities: what Papote knows of it.
                ("claude-opus-5-5", "Claude Opus 5.5", true, true, true),
                // Unknown: nothing it might refuse.
                ("claude-mystery-1", "claude-mystery-1", false, true, false),
            ]
        );
        let last = parse_page(&json!({ "data": [], "has_more": false, "last_id": "x" })).unwrap();
        assert_eq!(last.next, None);
        assert!(parse_page(&json!({ "error": {} })).is_err());
    }

    #[test]
    fn the_catalog_offers_the_builtin_list_until_the_api_answers() {
        let catalog = Catalog::default();
        let start = Instant::now();
        let ids = |c: &Catalog| {
            c.models()
                .into_iter()
                .map(|m| m.option.id)
                .collect::<Vec<_>>()
        };
        assert_eq!(
            ids(&catalog),
            ["claude-fable-5-2", "claude-opus-5-5", "claude-sonnet-5-5"]
        );
        assert!(catalog.adaptive_thinking("claude-opus-5-5"));
        assert!(!catalog.adaptive_thinking("claude-3-haiku-20240307"));
        assert!(catalog.stale(start));

        assert!(catalog.begin());
        assert!(!catalog.begin(), "one ask at a time");
        assert!(!catalog.stale(start), "an ask is under way");
        let failed = Err(ProviderError::new(
            ProviderErrorKind::Authentication,
            "no key",
        ));
        catalog.end(start, &failed);
        assert_eq!(ids(&catalog).len(), 3, "kept");
        assert!(!catalog.stale(start + Duration::from_secs(60)));
        assert!(catalog.stale(start + RETRY_AFTER_FAILURE));

        let haiku = parse_page(&json!({ "data": [
            { "id": "claude-haiku-5-0", "display_name": "Haiku 5" },
            { "id": "claude-opus-5-5", "display_name": "Opus 5.5",
              "capabilities": { "thinking": { "types": { "adaptive": { "supported": false } } } } },
        ] }))
        .unwrap();
        assert!(catalog.begin());
        catalog.end(start, &Ok(haiku.models));
        assert_eq!(ids(&catalog), ["claude-haiku-5-0", "claude-opus-5-5"]);
        assert!(
            !catalog.adaptive_thinking("claude-opus-5-5"),
            "the API's word wins"
        );
        assert!(!catalog.stale(start + RETRY_AFTER_FAILURE));
        assert!(catalog.stale(start + FRESH_FOR));

        assert!(catalog.begin());
        catalog.end(start, &Ok(Vec::new()));
        assert_eq!(ids(&catalog).len(), 2, "an empty answer is not taken");
    }
}
