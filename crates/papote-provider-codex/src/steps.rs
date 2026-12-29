//! Codex's events into Papote's segment events. The CLI's stream marks no model call, so the
//! steps are read from it ([`papote_provider_cli_common::steps`]):
//!
//! - a step starts with the first reasoning, answer text or tool call after the start or after
//!   a tool result;
//! - it ends when a call of it reaches Papote (the CLI runs a call once the model's answer
//!   names it) or when a tool result comes;
//! - the run's token counts come once, in `turn.completed`: they are given just before
//!   [`SegmentEvent::Finished`], so the last step carries the run's whole usage.
//!
//! A resumed thread the CLI no longer has is started anew under another id: a `thread.started`
//! that names another thread than the one resumed is [`SegmentEvent::SessionLost`].
//!
//! Pure: [`crate::segment`] feeds it and does the IO.

use crate::parse::Parsed;
use papote_core::outside::SegmentEvent;
use papote_core::provider::{ProviderEvent, Usage};
use papote_provider_cli_common::steps::{Flow, Out, Tracker};

/// The state of one segment's steps.
#[derive(Debug, Default)]
pub struct Steps {
    /// The model asked for, said as the one that runs (the CLI's stream names none).
    model: String,
    /// The thread resumed, if any.
    resuming: Option<String>,
    /// `thread.started` was read.
    pub started: bool,
    tracker: Tracker,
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
}

impl Flow for Steps {
    type Parsed = Parsed;

    fn tracker(&mut self) -> &mut Tracker {
        &mut self.tracker
    }

    fn started(&self) -> bool {
        self.started
    }

    fn last_error(&self) -> Option<&str> {
        self.last_error.as_deref()
    }

    /// The events of one parsed line.
    fn on_parsed(&mut self, parsed: Parsed) -> Vec<Out> {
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
                self.tracker.open_step(&mut out);
                out.push(Out::model(ProviderEvent::ThinkingDelta(text)));
            }
            Parsed::Text(text) => {
                self.tracker.open_step(&mut out);
                out.push(Out::model(ProviderEvent::TextDelta(text)));
            }
            Parsed::ToolUse { id, name, input } => {
                self.tracker.open_step(&mut out);
                out.push(Out::model(ProviderEvent::ToolCall { id, name, input }));
            }
            Parsed::ToolResult {
                id,
                content,
                is_error,
            } => self.tracker.tool_result(id, content, is_error, &mut out),
            Parsed::Notice(text) => out.push(Out::Event(SegmentEvent::Notice(text))),
            Parsed::StreamError(message) => {
                out.push(Out::Event(SegmentEvent::Notice(format!(
                    "Codex CLI: {message}"
                ))));
                self.last_error = Some(message);
            }
            Parsed::Done(usage) => {
                self.over = true;
                out.push(Out::model(ProviderEvent::Usage(usage)));
                out.push(Out::Event(SegmentEvent::Finished));
            }
            Parsed::Failed(error, usage) => {
                self.over = true;
                // The engine counts a step's usage when the step ends: a step carries it.
                if usage != Usage::default() {
                    self.tracker.open_step(&mut out);
                    out.push(Out::model(ProviderEvent::Usage(usage)));
                }
                self.tracker.close_step(&mut out);
                out.push(Out::Fail(error));
            }
        }
        out
    }
}

#[cfg(test)]
#[path = "steps_tests.rs"]
mod tests;
