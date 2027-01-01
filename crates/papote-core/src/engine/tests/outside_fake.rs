//! A fake outside agent whose segments are scripted, for the engine's tests.

use crate::choice::{ModelOption, ProviderKind};
use crate::engine::signal::Flag;
use crate::ids::{ConversationId, ToolCallId};
use crate::outside::{
    CompactRequest, NativeCompaction, OutsideAgent, SegmentEvent, SegmentImage, SegmentInbox,
    SegmentRequest, SegmentStream, ToolAnswer, ToolReply, ToolRequest,
};
use crate::provider::{
    EventStream, ModelPrice, ModelRequest, Provider, ProviderError, ProviderErrorKind,
    ProviderEvent, Usage,
};
use crate::slot_wait::SlotWait;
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
    /// The step's usage: input, output, cache writes and cache reads.
    Tokens([u64; 4]),
    /// The agent's own cost of what it ran since its last one, in micro-dollars.
    Cost(u64),
    EndStep,
    Ask(&'static str),
    /// A plan report with this status.
    Plan(&'static str),
    /// A plan report of the five-hour window: its utilization (0 to 1) and when it resets, in
    /// Unix seconds.
    FiveHour(f64, u64),
    /// A predicted next message.
    Suggest(&'static str),
    Fail(ProviderErrorKind),
    Lost,
    Budget,
    Finish,
    Hang,
    /// Waits until the inbox holds this many messages.
    WaitInbox(usize),
    /// Waits once, waking itself: what runs beside the turn gets in.
    Yield,
    /// Reports reading the next message of the inbox.
    Read,
    /// A result the agent made itself for this call, an error.
    Refused(&'static str, &'static str),
}

/// The fake's inbox: the texts handed to it, in order, and the segment waiting on it.
#[derive(Default)]
pub(super) struct FakeInbox {
    texts: Mutex<Vec<String>>,
    waiting: Mutex<Option<std::task::Waker>>,
}

impl FakeInbox {
    pub fn texts(&self) -> Vec<String> {
        self.texts.lock().unwrap().clone()
    }
}

impl SegmentInbox for FakeInbox {
    fn send(&self, text: String, _images: Vec<SegmentImage>) -> Result<(), ProviderError> {
        self.texts.lock().unwrap().push(text);
        if let Some(waker) = self.waiting.lock().unwrap().take() {
            waker.wake();
        }
        Ok(())
    }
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
    /// What its own compactions answer, in order; `Ok(None)` (it cannot) once none is left.
    pub native: Mutex<VecDeque<Result<Option<NativeCompaction>, ProviderError>>>,
    /// The compactions of its own it was asked for.
    pub compacts: Mutex<Vec<CompactRequest>>,
    /// What the next starts answer instead of a stream, in order (the request is kept).
    pub start_fails: Mutex<VecDeque<ProviderError>>,
    /// Where its segments take the person's messages; shared by all of them.
    pub inbox: Arc<FakeInbox>,
    /// Its segments take no message while they run: they wait for the next segment.
    pub no_inbox: std::sync::atomic::AtomicBool,
    /// Whether the agent can run a secret conversation (keeps no session).
    pub no_session: std::sync::atomic::AtomicBool,
    /// When set, a start and a compaction wait for a process slot until it is raised, saying
    /// so on their request.
    pub slot: Mutex<Option<Arc<Flag>>>,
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
    /// Makes every start and compaction wait for a slot until the flag returned is raised.
    pub fn no_free_slot(&self) -> Arc<Flag> {
        let freed = Arc::new(Flag::default());
        *self.slot.lock().unwrap() = Some(freed.clone());
        freed
    }
    /// Waits for a slot when none is free, as an adapter with slots does.
    async fn take_slot(&self, wait: &SlotWait) {
        let freed = self.slot.lock().unwrap().clone();
        if let Some(freed) = freed {
            let _waiting = wait.begin();
            freed.wait().await;
        }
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
    inbox: Option<Arc<FakeInbox>>,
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
    fn inbox(&self) -> Option<Arc<dyn SegmentInbox>> {
        self.inbox.clone().map(|i| i as Arc<dyn SegmentInbox>)
    }

    async fn next_event(&mut self) -> Option<Result<SegmentEvent, ProviderError>> {
        loop {
            match self.left.front() {
                Some(Do::WaitInbox(n)) => {
                    let n = *n;
                    let inbox = self.inbox.clone()?;
                    poll_fn(|cx| {
                        if inbox.texts.lock().unwrap().len() >= n {
                            return Poll::Ready(());
                        }
                        *inbox.waiting.lock().unwrap() = Some(cx.waker().clone());
                        Poll::Pending
                    })
                    .await;
                }
                Some(Do::Yield) => {
                    let mut waited = false;
                    poll_fn(|cx| {
                        if std::mem::replace(&mut waited, true) {
                            Poll::Ready(())
                        } else {
                            cx.waker().wake_by_ref();
                            Poll::Pending
                        }
                    })
                    .await;
                }
                _ => break,
            }
            self.left.pop_front();
        }
        let step = self.left.pop_front()?;
        let event = match step {
            Do::Read => SegmentEvent::UserMessageRead,
            Do::Refused(id, text) => SegmentEvent::ToolResult {
                call_id: ToolCallId(id.into()),
                content: text.into(),
                is_error: true,
            },
            Do::WaitInbox(_) | Do::Yield => unreachable!("waited on above"),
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
            Do::Tokens([input, output, written, read]) => {
                SegmentEvent::Model(ProviderEvent::Usage(Usage {
                    input_tokens: input,
                    output_tokens: output,
                    cache_read_tokens: read,
                    cache_write_tokens: written,
                }))
            }
            Do::Cost(micros) => SegmentEvent::Cost { micros },
            Do::EndStep => SegmentEvent::StepEnded,
            Do::Plan(status) => SegmentEvent::Plan(crate::outside::PlanUsage {
                status: status.into(),
                limit_type: None,
                resets_at: None,
                five_hour: None,
                seven_day: None,
                seven_day_overage: None,
                models: None,
                using_overage: false,
                reported_at: None,
            }),
            Do::FiveHour(utilization, resets_at) => SegmentEvent::Plan(crate::outside::PlanUsage {
                status: "allowed".into(),
                limit_type: Some("five_hour".into()),
                resets_at: Some(resets_at),
                five_hour: Some(crate::outside::PlanWindow {
                    utilization,
                    resets_at: Some(resets_at),
                }),
                seven_day: None,
                seven_day_overage: None,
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
    fn keeps_no_session(&self) -> bool {
        self.no_session.load(Ordering::SeqCst)
    }
    async fn start(
        &self,
        request: SegmentRequest,
    ) -> Result<Box<dyn SegmentStream>, ProviderError> {
        let wait = request.slot_wait.clone();
        self.requests.lock().unwrap().push(request);
        self.take_slot(&wait).await;
        if let Some(e) = self.start_fails.lock().unwrap().pop_front() {
            return Err(e);
        }
        let left = self
            .segments
            .lock()
            .unwrap()
            .pop_front()
            .unwrap_or_default();
        let inbox = (!self.no_inbox.load(Ordering::SeqCst)).then(|| self.inbox.clone());
        Ok(Box::new(Stream {
            left: left.into(),
            replies: self.replies.clone(),
            reply_images: self.reply_images.clone(),
            killed: self.killed.clone(),
            over: false,
            inbox,
        }))
    }
    async fn forget_conversation(&self, conv: &ConversationId) {
        self.forgotten.lock().unwrap().push(conv.clone());
    }
    async fn compact_session(
        &self,
        request: CompactRequest,
    ) -> Result<Option<NativeCompaction>, ProviderError> {
        let wait = request.slot_wait.clone();
        self.compacts.lock().unwrap().push(request);
        self.take_slot(&wait).await;
        self.native.lock().unwrap().pop_front().unwrap_or(Ok(None))
    }
}

#[async_trait]
impl Provider for FakeAgent {
    fn name(&self) -> &str {
        "claude-code"
    }
    fn price(&self, model: &str) -> ModelPrice {
        // Two rates as Claude Code's provider has them (1-hour cache writes, 2 × input): the
        // published one of `claude-opus-5-6` and the dearest of all, an unknown model's.
        let rate = |input, output, cache_read| ModelPrice {
            input,
            output,
            cache_read,
            cache_write: input * 2.0,
        };
        match model {
            "claude-opus-5-6" => return rate(4.0, 20.0, 0.2),
            "claude-mystery-9" => return rate(15.0, 75.0, 1.5),
            _ => {}
        }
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
            ModelOption::unnamed("default", true).with_takes_images(true),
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
