//! A fake outside agent whose segments are scripted, for the engine's tests.

use crate::choice::{ModelOption, ProviderKind};
use crate::ids::{ConversationId, ToolCallId};
use crate::outside::{
    OutsideAgent, SegmentEvent, SegmentImage, SegmentRequest, SegmentStream, ToolAnswer, ToolReply,
    ToolRequest,
};
use crate::provider::{
    EventStream, ModelPrice, ModelRequest, Provider, ProviderError, ProviderErrorKind,
    ProviderEvent, Usage,
};
use async_trait::async_trait;
use serde_json::Value;
use std::collections::VecDeque;
use std::future::poll_fn;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::task::Poll;

/// One scripted thing a segment does.
#[derive(Clone)]
pub(super) enum Do {
    Start(&'static str),
    Step,
    Text(&'static str),
    Call(&'static str, &'static str, Value),
    Usage(u64),
    EndStep,
    Ask(&'static str),
    /// A plan report with this status.
    Plan(&'static str),
    /// A predicted next message.
    Suggest(&'static str),
    Fail(ProviderErrorKind),
    Lost,
    Budget,
    Finish,
    Hang,
}

type Replies = Arc<Mutex<Vec<(String, String, bool)>>>;
/// The images of each reply, by call id, in the order sent.
type ReplyImages = Arc<Mutex<Vec<(String, Vec<SegmentImage>)>>>;

#[derive(Default)]
pub(super) struct FakeAgent {
    segments: Mutex<VecDeque<Vec<Do>>>,
    requests: Mutex<Vec<SegmentRequest>>,
    replies: Replies,
    reply_images: ReplyImages,
    /// Segments dropped before they ended: their process would be killed.
    pub killed: Arc<AtomicUsize>,
    /// The conversations it was told were purged.
    pub forgotten: Mutex<Vec<ConversationId>>,
}

impl FakeAgent {
    pub fn script(&self, segment: Vec<Do>) {
        self.segments.lock().unwrap().push_back(segment);
    }
    pub fn requests(&self) -> Vec<SegmentRequest> {
        self.requests.lock().unwrap().clone()
    }
    pub fn replies(&self) -> Vec<(String, String, bool)> {
        self.replies.lock().unwrap().clone()
    }
    pub fn reply_images(&self) -> Vec<(String, Vec<SegmentImage>)> {
        self.reply_images.lock().unwrap().clone()
    }
}

struct Reply(String, Replies, ReplyImages);

impl ToolReply for Reply {
    fn send(self: Box<Self>, answer: ToolAnswer) {
        self.2.lock().unwrap().push((self.0.clone(), answer.images));
        self.1
            .lock()
            .unwrap()
            .push((self.0, answer.content, answer.is_error));
    }
}

struct Stream {
    left: VecDeque<Do>,
    replies: Replies,
    reply_images: ReplyImages,
    killed: Arc<AtomicUsize>,
    over: bool,
}

impl Drop for Stream {
    fn drop(&mut self) {
        if !self.over {
            self.killed.fetch_add(1, Ordering::SeqCst);
        }
    }
}

#[async_trait]
impl SegmentStream for Stream {
    async fn next_event(&mut self) -> Option<Result<SegmentEvent, ProviderError>> {
        let step = self.left.pop_front()?;
        let event = match step {
            Do::Start(model) => SegmentEvent::Started {
                session_id: "s-1".into(),
                model: model.into(),
            },
            Do::Step => SegmentEvent::StepStarted,
            Do::Text(t) => SegmentEvent::Model(ProviderEvent::TextDelta(t.into())),
            Do::Call(id, name, input) => SegmentEvent::Model(ProviderEvent::ToolCall {
                id: id.into(),
                name: name.into(),
                input,
            }),
            Do::Usage(n) => SegmentEvent::Model(ProviderEvent::Usage(Usage {
                input_tokens: n,
                ..Usage::default()
            })),
            Do::EndStep => SegmentEvent::StepEnded,
            Do::Plan(status) => SegmentEvent::Plan(crate::outside::PlanUsage {
                status: status.into(),
                limit_type: None,
                resets_at: None,
                five_hour: None,
                seven_day: None,
                models: None,
                using_overage: false,
                reported_at: None,
            }),
            Do::Suggest(text) => SegmentEvent::Suggestion(text.into()),
            Do::Ask(id) => SegmentEvent::ToolRequest(ToolRequest {
                call_id: ToolCallId(id.into()),
                reply: Box::new(Reply(
                    id.into(),
                    self.replies.clone(),
                    self.reply_images.clone(),
                )),
            }),
            Do::Fail(kind) => {
                self.over = true;
                return Some(Err(ProviderError::new(kind, "it broke")));
            }
            Do::Lost => {
                self.over = true;
                SegmentEvent::SessionLost
            }
            Do::Budget => {
                self.over = true;
                SegmentEvent::BudgetReached
            }
            Do::Finish => {
                self.over = true;
                SegmentEvent::Finished
            }
            Do::Hang => {
                poll_fn(|_| Poll::<()>::Pending).await;
                return None;
            }
        };
        Some(Ok(event))
    }
}

#[async_trait]
impl OutsideAgent for FakeAgent {
    fn new_session_id(&self) -> String {
        "s-1".into()
    }
    async fn start(
        &self,
        request: SegmentRequest,
    ) -> Result<Box<dyn SegmentStream>, ProviderError> {
        self.requests.lock().unwrap().push(request);
        let left = self
            .segments
            .lock()
            .unwrap()
            .pop_front()
            .unwrap_or_default();
        Ok(Box::new(Stream {
            left: left.into(),
            replies: self.replies.clone(),
            reply_images: self.reply_images.clone(),
            killed: self.killed.clone(),
            over: false,
        }))
    }
    async fn forget_conversation(&self, conv: &ConversationId) {
        self.forgotten.lock().unwrap().push(conv.clone());
    }
}

#[async_trait]
impl Provider for FakeAgent {
    fn name(&self) -> &str {
        "claude-code"
    }
    fn price(&self, model: &str) -> ModelPrice {
        // A million tokens cost a dollar on the model that ran, ten elsewhere.
        let p = if model == "claude-ran" { 1.0 } else { 10.0 };
        ModelPrice {
            input: p,
            output: p,
            cache_read: p,
            cache_write: p,
        }
    }
    fn models(&self) -> Vec<ModelOption> {
        vec![
            ModelOption {
                takes_images: true,
                ..ModelOption::unnamed("default", true)
            },
            ModelOption::unnamed("blind", false),
        ]
    }
    fn kind(&self) -> ProviderKind {
        ProviderKind::OutsideAgent
    }
    fn outside(&self) -> Option<&dyn OutsideAgent> {
        Some(self)
    }
    async fn stream(&self, _: &ModelRequest) -> Result<Box<dyn EventStream>, ProviderError> {
        Err(ProviderError::new(
            ProviderErrorKind::Other,
            "whole turns only",
        ))
    }
}
