//! Codex's events into Papote's segment events. The CLI's stream marks no model call, so the
//! steps are read from it:
//!
//! - a step starts with the first reasoning, answer text or tool call after the start or after
//!   a tool result;
//! - it ends when a call of it reaches Papote (the CLI runs a call once the model's answer
//!   names it) or when a tool result comes, so the engine, which serves a call only once its
//!   step is whole, is never left waiting on a call the CLI waits on in turn;
//! - the run's token counts come once, in `turn.completed`: they are given just before
//!   [`SegmentEvent::Finished`], so the last step carries the run's whole usage.
//!
//! A resumed thread the CLI no longer has is started anew under another id: a `thread.started`
//! that names another thread than the one resumed is [`SegmentEvent::SessionLost`].
//!
//! Pure: [`crate::segment`] feeds it and does the IO.

use crate::parse::Parsed;
use papote_core::ids::ToolCallId;
use papote_core::outside::SegmentEvent;
use papote_core::provider::{ProviderError, ProviderEvent, Usage};
use std::collections::HashSet;

/// What the segment answers next.
#[derive(Debug)]
pub(crate) enum Out {
    /// An event for the engine.
    Event(SegmentEvent),
    /// The segment fails with this; nothing follows.
    Fail(ProviderError),
}

/// The state of one segment's steps.
#[derive(Debug, Default)]
pub(crate) struct Steps {
    /// The model asked for, said as the one that runs (the CLI's stream names none).
    model: String,
    /// The thread resumed, if any.
    resuming: Option<String>,
    /// `thread.started` was read.
    pub started: bool,
    /// A step is open.
    open: bool,
    /// The calls Papote was asked to run: the CLI's own result for them is not passed on.
    served: HashSet<String>,
    /// The last stream error, for a run that ends with no word of its own.
    pub last_error: Option<String>,
    /// The run is over.
    pub over: bool,
}

impl Steps {
    /// The steps of a segment running `model`, resuming thread `resuming` if any.
    pub(crate) fn new(model: &str, resuming: Option<&str>) -> Self {
        Self {
            model: model.to_owned(),
            resuming: resuming.map(str::to_owned),
            ..Self::default()
        }
    }

    /// The events of one parsed line.
    pub(crate) fn on_parsed(&mut self, parsed: Parsed) -> Vec<Out> {
        let mut out = Vec::new();
        match parsed {
            Parsed::Started { thread_id } => {
                self.started = true;
                if self.resuming.as_ref().is_some_and(|id| *id != thread_id) {
                    self.over = true;
                    out.push(Out::Event(SegmentEvent::SessionLost));
                } else {
                    out.push(Out::Event(SegmentEvent::Started {
                        session_id: thread_id,
                        model: self.model.clone(),
                    }));
                }
            }
            Parsed::Thinking(text) => {
                self.open_step(&mut out);
                out.push(model(ProviderEvent::ThinkingDelta(text)));
            }
            Parsed::Text(text) => {
                self.open_step(&mut out);
                out.push(model(ProviderEvent::TextDelta(text)));
            }
            Parsed::ToolUse { id, name, input } => {
                self.open_step(&mut out);
                out.push(model(ProviderEvent::ToolCall { id, name, input }));
            }
            Parsed::ToolResult {
                id,
                content,
                is_error,
            } => {
                self.close_step(&mut out);
                if !self.served.contains(&id) {
                    out.push(Out::Event(SegmentEvent::ToolResult {
                        call_id: ToolCallId(id),
                        content,
                        is_error,
                    }));
                }
            }
            Parsed::Notice(text) => out.push(Out::Event(SegmentEvent::Notice(text))),
            Parsed::StreamError(message) => {
                out.push(Out::Event(SegmentEvent::Notice(format!(
                    "Codex CLI: {message}"
                ))));
                self.last_error = Some(message);
            }
            Parsed::Done(usage) => {
                self.over = true;
                out.push(model(ProviderEvent::Usage(usage)));
                out.push(Out::Event(SegmentEvent::Finished));
            }
            Parsed::Failed(error, usage) => {
                self.over = true;
                // The engine counts a step's usage when the step ends: a step carries it.
                if usage != Usage::default() {
                    self.open_step(&mut out);
                    out.push(model(ProviderEvent::Usage(usage)));
                }
                self.close_step(&mut out);
                out.push(Out::Fail(error));
            }
        }
        out
    }

    /// A call of the open step reached Papote: the step ends before the call is handed over.
    pub(crate) fn before_request(&mut self, call: &ToolCallId) -> Vec<Out> {
        self.served.insert(call.0.clone());
        let mut out = Vec::new();
        self.close_step(&mut out);
        out
    }

    fn open_step(&mut self, out: &mut Vec<Out>) {
        if !self.open {
            self.open = true;
            out.push(Out::Event(SegmentEvent::StepStarted));
        }
    }

    fn close_step(&mut self, out: &mut Vec<Out>) {
        if self.open {
            self.open = false;
            out.push(Out::Event(SegmentEvent::StepEnded));
        }
    }
}

fn model(event: ProviderEvent) -> Out {
    Out::Event(SegmentEvent::Model(event))
}

#[cfg(test)]
#[path = "steps_tests.rs"]
mod tests;
