//! A segment's events from a CLI whose stream marks no model call, so the steps are read from
//! it: a step starts with the first output after the start or after a tool result, and ends
//! when a call of it reaches Papote or when a tool result comes. The engine serves a call only
//! once its step is whole, so it is never left waiting on a call the CLI waits on in turn.
//!
//! Pure: [`crate::segment::Segment`] feeds a CLI's [`Flow`] and does the IO.

use papote_core::ids::ToolCallId;
use papote_core::outside::SegmentEvent;
use papote_core::provider::{ProviderError, ProviderEvent};
use std::collections::HashSet;

/// What the segment answers next.
#[derive(Debug)]
pub enum Out {
    /// An event for the engine.
    Event(SegmentEvent),
    /// The segment fails with this; nothing follows.
    Fail(ProviderError),
}

impl Out {
    /// A model event for the engine.
    pub fn model(event: ProviderEvent) -> Self {
        Self::Event(SegmentEvent::Model(event))
    }
}

/// How a CLI's parsed lines become the segment's events.
pub trait Flow: Send + 'static {
    /// What a stdout line says.
    type Parsed: Send + 'static;

    /// The steps' state.
    fn tracker(&mut self) -> &mut Tracker;

    /// The events of one parsed line.
    fn on_parsed(&mut self, parsed: Self::Parsed) -> Vec<Out>;

    /// The CLI said it started.
    fn started(&self) -> bool;

    /// The last stream error, for a run that ends with no word of its own.
    fn last_error(&self) -> Option<&str> {
        None
    }

    /// A call of the open step reached Papote: the step ends before the call is handed over.
    fn before_request(&mut self, call: &ToolCallId) -> Vec<Out> {
        self.tracker().before_request(call)
    }
}

/// Which step is open, and which calls Papote was asked to run.
#[derive(Debug, Default)]
pub struct Tracker {
    open: bool,
    /// The CLI's own result for these is not passed on.
    served: HashSet<String>,
}

impl Tracker {
    /// Starts a step unless one is open.
    pub fn open_step(&mut self, out: &mut Vec<Out>) {
        if !self.open {
            self.open = true;
            out.push(Out::Event(SegmentEvent::StepStarted));
        }
    }

    /// Ends the open step, if any.
    pub fn close_step(&mut self, out: &mut Vec<Out>) {
        if self.open {
            self.open = false;
            out.push(Out::Event(SegmentEvent::StepEnded));
        }
    }

    /// Records that call `call` reached Papote; the events that end the step it was in.
    pub fn before_request(&mut self, call: &ToolCallId) -> Vec<Out> {
        self.served.insert(call.0.clone());
        let mut out = Vec::new();
        self.close_step(&mut out);
        out
    }

    /// A tool result the CLI recorded: it ends the step, and is passed on unless Papote ran
    /// the call.
    pub fn tool_result(&mut self, id: String, content: String, is_error: bool, out: &mut Vec<Out>) {
        self.close_step(out);
        if !self.served.contains(&id) {
            out.push(Out::Event(SegmentEvent::ToolResult {
                call_id: ToolCallId(id),
                content,
                is_error,
            }));
        }
    }
}

#[cfg(test)]
#[path = "steps_tests.rs"]
mod tests;
