//! The `Provider` port and the three agent-run layers combined per provider.
//!
//! The Engine (the loop, in [`crate::engine`]) only sees [`Provider`]. A provider with an
//! HTTP API is built as a [`LayeredProvider`] from three traits:
//! [`Presentation`] (history → request body), [`Network`] (auth, streaming, retries → raw frames)
//! and [`Parsing`] (raw frames → [`ProviderEvent`]s). Presentation and Parsing are pure; Network
//! does the IO and lives in an adapter crate.

use crate::agent_file::Tier;
use crate::choice::{Effort, ModelOption, ProviderKind};
use crate::ids::AttachmentId;
use crate::message::Message;
use async_trait::async_trait;
use serde_json::Value;
use std::collections::{BTreeMap, VecDeque};

/// A tool as the model sees it: wire name (`papote__ask`), description, input schema. Built
/// with [`ToolSpec::new`] outside this crate, so a field added here breaks no caller.
#[derive(Debug, Clone, PartialEq)]
pub struct ToolSpec {
    /// Wire name: `<plugin>__<tool>`.
    pub name: String,
    /// What it is for.
    pub description: String,
    /// JSON Schema of its arguments.
    pub input_schema: Value,
    /// Its definition may be left out of the start of the request and loaded by the model when
    /// it needs it ([`crate::agent_file::mark_deferred`]: the agent's `upfrontTools` leave it
    /// out).
    /// Only where a definition is read: the tool is offered, permitted and judged the same. A
    /// provider that cannot defer (every one but Claude Code's) sends it upfront. Default
    /// false.
    pub deferred: bool,
}

impl ToolSpec {
    /// A tool sent upfront.
    pub fn new(
        name: impl Into<String>,
        description: impl Into<String>,
        input_schema: Value,
    ) -> Self {
        Self {
            name: name.into(),
            description: description.into(),
            input_schema,
            deferred: false,
        }
    }

    /// This tool, its definition deferred or not ([`ToolSpec::deferred`]).
    pub fn with_deferred(mut self, deferred: bool) -> Self {
        self.deferred = deferred;
        self
    }
}

/// One model call, provider-neutral. `messages` are complete and every tool call has a result.
#[derive(Debug, Clone, PartialEq)]
pub struct ModelRequest {
    /// The model id at this provider.
    pub model: String,
    /// The instructions.
    pub system: String,
    /// The LLM history.
    pub messages: Vec<Message>,
    /// The tools offered.
    pub tools: Vec<ToolSpec>,
    /// Cap on output tokens.
    pub max_tokens: u32,
    /// The effort to ask for; `None` leaves the provider's default. The engine sets it only
    /// for a model whose [`ModelOption::takes_effort`] is true.
    pub effort: Option<Effort>,
    /// The bytes of the images of `messages` ([`crate::message::Block::Image`]), by
    /// attachment, loaded by the engine so presentation stays pure. Empty for a model that
    /// reads no image: its presentation writes [`crate::attachment::not_sent`] for each.
    /// An image whose bytes are gone reaches the request as a text block already
    /// ([`crate::attachment::unavailable`]), so every `Image` left has its bytes here when
    /// the model reads images.
    pub attachments: BTreeMap<AttachmentId, Vec<u8>>,
}

/// Token counts of one model call.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Usage {
    /// Input tokens billed at the base rate.
    pub input_tokens: u64,
    /// Output tokens.
    pub output_tokens: u64,
    /// Input tokens read from the prompt cache.
    pub cache_read_tokens: u64,
    /// Input tokens written to the prompt cache.
    pub cache_write_tokens: u64,
}

impl Usage {
    /// The context the call ended with, in tokens: everything it read (base, cached and
    /// written to the cache) and what it wrote, which the next call reads back.
    pub fn context_tokens(&self) -> u64 {
        self.input_tokens
            .saturating_add(self.cache_read_tokens)
            .saturating_add(self.cache_write_tokens)
            .saturating_add(self.output_tokens)
    }
}

/// A normalized event of a streamed answer.
#[derive(Debug, Clone, PartialEq)]
pub enum ProviderEvent {
    /// More answer text.
    TextDelta(String),
    /// More reasoning text.
    ThinkingDelta(String),
    /// The signature closing the current reasoning block.
    ThinkingSignature(String),
    /// A whole encrypted reasoning block.
    RedactedThinking(String),
    /// A whole tool call. `name` is the wire name (`papote__ask`).
    ToolCall {
        /// The provider's call id.
        id: String,
        /// Wire name.
        name: String,
        /// Arguments.
        input: Value,
    },
    /// The call's usage so far: the whole of it, not an addition. A provider gives it as soon
    /// as it knows (the input, before the answer) and again as it grows; the last one counts,
    /// so a call stopped midway is charged what had been given.
    Usage(Usage),
    /// The answer is whole; the provider's stop reason.
    Finished(String),
}

/// What went wrong, in the terms of the `turn-failed` card.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProviderErrorKind {
    /// Unreachable or overloaded.
    Unavailable,
    /// Asked to wait.
    RateLimit,
    /// The request does not fit the context window.
    ContextFull,
    /// Missing or refused key.
    Authentication,
    /// Anything else.
    Other,
}

impl ProviderErrorKind {
    /// The words an error's text starts with.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Unavailable => "unavailable",
            Self::RateLimit => "rate limited",
            Self::ContextFull => "context full",
            Self::Authentication => "authentication failed",
            Self::Other => "provider error",
        }
    }
}

/// A provider failure. `message` must already have secrets removed.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("{}: {message}", .kind.as_str())]
pub struct ProviderError {
    /// The kind.
    pub kind: ProviderErrorKind,
    /// Text for the person, secrets removed.
    pub message: String,
    /// Wait the provider asked for.
    pub retry_after_seconds: Option<u32>,
}

impl ProviderError {
    /// A failure without a wait.
    pub fn new(kind: ProviderErrorKind, message: impl Into<String>) -> Self {
        Self {
            kind,
            message: message.into(),
            retry_after_seconds: None,
        }
    }
}

/// Prices of a model in US dollars per million tokens. Tokens × price = millionths of a dollar.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ModelPrice {
    /// Base input.
    pub input: f64,
    /// Output.
    pub output: f64,
    /// Cache reads.
    pub cache_read: f64,
    /// Cache writes.
    pub cache_write: f64,
}

impl ModelPrice {
    /// Cost of `usage` in millionths of a US dollar, rounded up so a cap is never undercounted.
    pub fn cost_micros(&self, usage: &Usage) -> u64 {
        let micros = usage.input_tokens as f64 * self.input
            + usage.output_tokens as f64 * self.output
            + usage.cache_read_tokens as f64 * self.cache_read
            + usage.cache_write_tokens as f64 * self.cache_write;
        if micros.is_finite() && micros > 0.0 {
            // Saturating cast; costs never approach u64::MAX micros.
            micros.ceil() as u64
        } else {
            0
        }
    }
}

/// The stream of one model call.
#[async_trait]
pub trait EventStream: Send {
    /// The next event; `None` once the stream is over.
    async fn next_event(&mut self) -> Option<Result<ProviderEvent, ProviderError>>;
}

/// A model provider as the Engine sees it.
#[async_trait]
pub trait Provider: Send + Sync {
    /// Its id, as in `provider/model` (`anthropic`).
    fn name(&self) -> &str;
    /// Its display name (`Anthropic`), for the chip and Settings; its id unless it says.
    fn label(&self) -> &str {
        self.name()
    }
    /// The price of a model. Unknown models get a conservative (high) price so caps still bind.
    fn price(&self, model: &str) -> ModelPrice;
    /// The models it offers, for the header chip and to check a change of model. May be empty
    /// (a [`LayeredProvider`] over an empty price table): a provider does not know its default
    /// model, so [`crate::providers::Providers::options`] adds that one when it is missing.
    fn models(&self) -> Vec<ModelOption>;
    /// Papote's default model for each tier it names, when its ids carry no `haiku`, `sonnet`
    /// or `opus` for [`crate::tiers`] to find (Mistral's `mistral-small-latest`). A tier left
    /// out, or naming a model it does not offer, falls back to those family names. None unless
    /// it says.
    fn tier_defaults(&self) -> BTreeMap<Tier, String> {
        BTreeMap::new()
    }
    /// Its kind, for the shell; a model API unless it says.
    fn kind(&self) -> ProviderKind {
        ProviderKind::Api
    }
    /// The outside agent behind it, when it runs whole turns (then the engine never calls
    /// [`Provider::stream`]).
    fn outside(&self) -> Option<&dyn crate::outside::OutsideAgent> {
        None
    }
    /// Starts one model call.
    async fn stream(&self, request: &ModelRequest) -> Result<Box<dyn EventStream>, ProviderError>;
}

/// Presentation layer: builds the provider's request body from a neutral request. Pure.
pub trait Presentation: Send + Sync {
    /// The JSON body.
    fn present(&self, request: &ModelRequest) -> Result<Value, ProviderError>;
}

/// A raw frame of a streamed response (an SSE event).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RawFrame {
    /// The SSE `event:` field.
    pub event: Option<String>,
    /// The SSE `data:` field, lines joined with `\n`.
    pub data: String,
}

/// The raw frames of one call.
#[async_trait]
pub trait RawStream: Send {
    /// The next frame; `None` at the end.
    async fn next_frame(&mut self) -> Option<Result<RawFrame, ProviderError>>;
}

/// Network layer: auth, the HTTP call, retries before the stream starts. Does the IO.
#[async_trait]
pub trait Network: Send + Sync {
    /// Sends `body` and returns the response's frames.
    async fn open(&self, body: Value) -> Result<Box<dyn RawStream>, ProviderError>;
}

/// Parsing layer: a fresh [`Parser`] per call. Pure.
pub trait Parsing: Send + Sync {
    /// A parser for one call.
    fn parser(&self) -> Box<dyn Parser>;
}

/// Turns frames into normalized events, keeping state across frames (partial tool input, usage).
pub trait Parser: Send {
    /// Events for one frame. An error frame becomes `Err`.
    fn feed(&mut self, frame: RawFrame) -> Result<Vec<ProviderEvent>, ProviderError>;
    /// Called once the frames end: a stream that ended without finishing is an error.
    fn finish(&mut self) -> Result<Vec<ProviderEvent>, ProviderError>;
    /// What the answer already says when it fails before its end (a transport error, an
    /// error frame, a stream cut short): given before the error, so the usage already read is
    /// counted toward the caps and the budget. None by default.
    fn salvage(&mut self) -> Vec<ProviderEvent> {
        Vec::new()
    }
}

/// Prices by model id, with a fallback for models it does not know.
#[derive(Debug, Clone, PartialEq)]
pub struct PriceTable {
    /// Known models.
    pub models: Vec<(String, ModelPrice)>,
    /// For any other model.
    pub fallback: ModelPrice,
}

impl PriceTable {
    /// The price of `model`.
    pub fn price(&self, model: &str) -> ModelPrice {
        self.models
            .iter()
            .find(|(m, _)| m == model)
            .map_or(self.fallback, |(_, p)| *p)
    }
}

/// A provider made of the three layers.
pub struct LayeredProvider<P, N, R> {
    name: String,
    label: Option<String>,
    prices: PriceTable,
    models: Vec<ModelOption>,
    presentation: P,
    network: N,
    parsing: R,
}

impl<P: Presentation, N: Network, R: Parsing> LayeredProvider<P, N, R> {
    /// Combines the layers under a provider name. Its models are those of `prices`, taking no
    /// effort, until [`LayeredProvider::with_models`] says otherwise.
    pub fn new(
        name: impl Into<String>,
        prices: PriceTable,
        presentation: P,
        network: N,
        parsing: R,
    ) -> Self {
        let models = prices
            .models
            .iter()
            .map(|(id, _)| ModelOption::unnamed(id.clone(), false))
            .collect();
        Self {
            name: name.into(),
            label: None,
            prices,
            models,
            presentation,
            network,
            parsing,
        }
    }

    /// Gives it a display name; without one its label is its id.
    pub fn with_label(mut self, label: impl Into<String>) -> Self {
        self.label = Some(label.into());
        self
    }

    /// Replaces the models it offers.
    pub fn with_models(mut self, models: Vec<ModelOption>) -> Self {
        self.models = models;
        self
    }
}

#[async_trait]
impl<P: Presentation, N: Network, R: Parsing> Provider for LayeredProvider<P, N, R> {
    fn name(&self) -> &str {
        &self.name
    }

    fn label(&self) -> &str {
        self.label.as_deref().unwrap_or(&self.name)
    }

    fn price(&self, model: &str) -> ModelPrice {
        self.prices.price(model)
    }

    fn models(&self) -> Vec<ModelOption> {
        self.models.clone()
    }

    async fn stream(&self, request: &ModelRequest) -> Result<Box<dyn EventStream>, ProviderError> {
        let body = self.presentation.present(request)?;
        let raw = self.network.open(body).await?;
        Ok(Box::new(LayeredStream {
            raw,
            parser: self.parsing.parser(),
            queue: VecDeque::new(),
            done: false,
            failure: None,
        }))
    }
}

struct LayeredStream {
    raw: Box<dyn RawStream>,
    parser: Box<dyn Parser>,
    queue: VecDeque<ProviderEvent>,
    done: bool,
    /// The error that ended the stream, given once what the parser salvaged is.
    failure: Option<ProviderError>,
}

#[async_trait]
impl EventStream for LayeredStream {
    async fn next_event(&mut self) -> Option<Result<ProviderEvent, ProviderError>> {
        loop {
            if let Some(event) = self.queue.pop_front() {
                return Some(Ok(event));
            }
            if self.done {
                return self.failure.take().map(Err);
            }
            let parsed = match self.raw.next_frame().await {
                Some(Ok(frame)) => self.parser.feed(frame),
                Some(Err(e)) => Err(e),
                None => {
                    self.done = true;
                    self.parser.finish()
                }
            };
            match parsed {
                Ok(events) => self.queue.extend(events),
                Err(e) => {
                    self.done = true;
                    self.queue.extend(self.parser.salvage());
                    self.failure = Some(e);
                }
            }
        }
    }
}
