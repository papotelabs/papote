//! What reaches a segment's channel ([`Item`]) and how a CLI's stdout lines become it
//! ([`Parse`], read by [`crate::output::read_stdout`]).

use crate::output::Lines;
use crate::seen::Announced;
use papote_core::outside::ToolRequest;

/// What reaches the segment's stream. `P` is what a stdout line says.
pub enum Item<P> {
    /// What a stdout line said.
    Line(P),
    /// A call from the endpoint.
    Request(ToolRequest),
    /// A stdout line was over the limit.
    TooLong,
    /// The process tree holds this many bytes, over the memory cap ([`crate::memory`]).
    OverMemory(u64),
    /// Stdout ended.
    Eof,
}

/// A CLI's reader of its stdout lines.
pub trait Parse: Send + 'static {
    /// What a line says.
    type Parsed: Send + 'static;

    /// What `text` says; `None` for a line to skip.
    fn line(&self, text: &str) -> Option<Self::Parsed>;

    /// The call `parsed` announces, when it is a tool call.
    fn announced(parsed: &Self::Parsed) -> Option<Announced>;
}

/// A parser's lines as the segment's items.
pub(crate) struct Stream<P>(pub P);

impl<P: Parse> Lines for Stream<P> {
    type Item = Item<P::Parsed>;

    fn line(&mut self, text: &str) -> Option<(Self::Item, Option<Announced>)> {
        let parsed = self.0.line(text)?;
        let call = P::announced(&parsed);
        Some((Item::Line(parsed), call))
    }

    fn too_long(&self) -> Self::Item {
        Item::TooLong
    }

    fn eof(&self) -> Self::Item {
        Item::Eof
    }
}

#[cfg(test)]
#[path = "stream_tests.rs"]
mod tests;
