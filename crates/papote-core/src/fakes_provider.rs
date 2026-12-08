//! The scripted provider of [`super`]: plays queued answers in order.

use super::lock;
use crate::choice::ModelOption;
use crate::provider::{
    EventStream, ModelPrice, ModelRequest, Provider, ProviderError, ProviderErrorKind,
    ProviderEvent,
};
use async_trait::async_trait;
use std::collections::VecDeque;
use std::sync::Mutex;

/// What a scripted call does.
#[derive(Debug, Clone)]
pub enum Script {
    /// The call opens and yields these items, then ends.
    Stream(Vec<Result<ProviderEvent, ProviderError>>),
    /// The call fails before streaming.
    Refuse(ProviderError),
    /// The call opens and yields these items, then waits forever without ending, as a model
    /// still answering: for stopping a turn mid-stream.
    Hang(Vec<Result<ProviderEvent, ProviderError>>),
    /// As [`Script::Stream`], but the call waits once before its first item (and wakes itself
    /// at once): what runs beside the turn gets in while the model answers.
    Paused(Vec<Result<ProviderEvent, ProviderError>>),
}

/// A provider that plays scripted answers in order and records the requests it got.
/// Named `fake` unless built with [`ScriptedProvider::named`]; offers `fake-model`, which
/// takes an effort and reads images, and `fake-small`, which does neither.
#[derive(Debug, Default)]
pub struct ScriptedProvider {
    name: Option<String>,
    scripts: Mutex<VecDeque<Script>>,
    requests: Mutex<Vec<ModelRequest>>,
}

impl ScriptedProvider {
    /// A scripted provider with another id, to stand for a second provider.
    pub fn named(name: &str) -> Self {
        Self {
            name: Some(name.to_owned()),
            ..Default::default()
        }
    }

    /// Queues one call's script.
    pub fn push(&self, script: Script) {
        lock(&self.scripts).push_back(script);
    }

    /// Queues a call answering `text` (in two chunks) and finishing.
    pub fn push_text(&self, text: &str) {
        let mid = text.char_indices().nth(text.chars().count() / 2);
        let (a, b) = text.split_at(mid.map_or(0, |(i, _)| i));
        self.push(Script::Stream(vec![
            Ok(ProviderEvent::TextDelta(a.to_owned())),
            Ok(ProviderEvent::TextDelta(b.to_owned())),
            Ok(ProviderEvent::Usage(Default::default())),
            Ok(ProviderEvent::Finished("end_turn".into())),
        ]));
    }

    /// Queues a call making one tool call.
    pub fn push_tool_call(&self, id: &str, wire_name: &str, input: serde_json::Value) {
        self.push(Script::Stream(vec![
            Ok(ProviderEvent::ToolCall {
                id: id.into(),
                name: wire_name.into(),
                input,
            }),
            Ok(ProviderEvent::Finished("tool_use".into())),
        ]));
    }

    /// The requests received so far.
    pub fn requests(&self) -> Vec<ModelRequest> {
        lock(&self.requests).clone()
    }
}

/// $1 per million input tokens and $2 per million output tokens: easy sums in tests.
pub const FAKE_PRICE: ModelPrice = ModelPrice {
    input: 1.0,
    output: 2.0,
    cache_read: 0.1,
    cache_write: 1.25,
};

struct ScriptStream {
    items: VecDeque<Result<ProviderEvent, ProviderError>>,
    hang: bool,
    /// Waits once before the next item.
    pause: bool,
}

#[async_trait]
impl EventStream for ScriptStream {
    async fn next_event(&mut self) -> Option<Result<ProviderEvent, ProviderError>> {
        if std::mem::take(&mut self.pause) {
            let mut waited = false;
            std::future::poll_fn(|cx| {
                if std::mem::replace(&mut waited, true) {
                    std::task::Poll::Ready(())
                } else {
                    cx.waker().wake_by_ref();
                    std::task::Poll::Pending
                }
            })
            .await;
        }
        match self.items.pop_front() {
            Some(item) => Some(item),
            None if self.hang => std::future::pending().await,
            None => None,
        }
    }
}

#[async_trait]
impl Provider for ScriptedProvider {
    fn name(&self) -> &str {
        self.name.as_deref().unwrap_or("fake")
    }

    fn price(&self, _model: &str) -> ModelPrice {
        FAKE_PRICE
    }

    fn models(&self) -> Vec<ModelOption> {
        [("fake-model", true), ("fake-small", false)]
            .into_iter()
            .map(|(id, reads)| ModelOption {
                takes_images: reads,
                ..ModelOption::unnamed(id, reads)
            })
            .collect()
    }

    async fn stream(&self, request: &ModelRequest) -> Result<Box<dyn EventStream>, ProviderError> {
        lock(&self.requests).push(request.clone());
        match lock(&self.scripts).pop_front() {
            Some(Script::Stream(items)) => Ok(Box::new(ScriptStream {
                items: items.into(),
                hang: false,
                pause: false,
            })),
            Some(Script::Hang(items)) => Ok(Box::new(ScriptStream {
                items: items.into(),
                hang: true,
                pause: false,
            })),
            Some(Script::Paused(items)) => Ok(Box::new(ScriptStream {
                items: items.into(),
                hang: false,
                pause: true,
            })),
            Some(Script::Refuse(e)) => Err(e),
            None => Err(ProviderError::new(
                ProviderErrorKind::Other,
                "the scripted provider has no script left",
            )),
        }
    }
}
