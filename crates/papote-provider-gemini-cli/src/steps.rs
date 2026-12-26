//! Gemini's events into Papote's segment events. The CLI's stream marks no model call, so the
//! steps are read from it ([`papote_provider_cli_common::steps`]):
//!
//! - a step starts with the first answer text or tool call after the start or after a tool
//!   result;
//! - it ends when a call of it reaches Papote (the CLI runs tools only once the model's answer
//!   is whole) or when a tool result comes;
//! - the run's token counts come once, in `result`: they are given just before
//!   [`SegmentEvent::Finished`], so the last step carries the run's whole usage.
//!
//! Pure: [`crate::segment`] feeds it and does the IO.

use crate::parse::Parsed;
use papote_core::outside::SegmentEvent;
use papote_core::provider::{ProviderEvent, Usage};
use papote_provider_cli_common::steps::{Flow, Out, Tracker};

/// The state of one segment's steps.
#[derive(Debug, Default)]
pub struct Steps {
    /// `init` was read.
    pub started: bool,
    tracker: Tracker,
    /// The run is over (`result` read).
    pub over: bool,
}

impl Flow for Steps {
    type Parsed = Parsed;

    fn tracker(&mut self) -> &mut Tracker {
        &mut self.tracker
    }

    fn started(&self) -> bool {
        self.started
    }

    /// The events of one parsed line.
    fn on_parsed(&mut self, parsed: Parsed) -> Vec<Out> {
        let mut out = Vec::new();
        match parsed {
            Parsed::Init { session_id, model } => {
                self.started = true;
                out.push(Out::Event(SegmentEvent::Started { session_id, model }));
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
                    self.tracker.close_step(&mut out);
                }
                out.push(Out::Fail(error));
            }
        }
        out
    }
}

#[cfg(test)]
#[path = "steps_tests.rs"]
mod tests;
