//! A segment's pipes, as the CLI providers share them
//! ([`papote_provider_cli_common::output`]): the prompt written on stdin, which is then closed
//! (the CLI reads its prompt to the end of its input); stdout read line by line into the
//! segment's bounded channel; stderr logged with the credential removed, its tail kept for a
//! failure's message. Each read in bounded pieces.

use crate::mcp::Route;
use crate::parse::{Parsed, Parser};
use crate::segment::Item;
use papote_provider_cli_common::output::{self as shared, Lines};
use papote_provider_cli_common::seen::Announced;
use std::sync::{Arc, Mutex};
use tokio::io::AsyncRead;
use tokio::sync::mpsc;

pub(crate) use shared::write_prompt;

/// Gemini's stdout lines as the segment's items: a line over the limit is [`Item::TooLong`].
struct Stream(Parser);

impl Lines for Stream {
    type Item = Item;

    fn line(&mut self, text: &str) -> Option<(Item, Option<Announced>)> {
        let parsed = self.0.line(text)?;
        let call = match &parsed {
            Parsed::ToolUse { id, name, input } => Some(Announced {
                id: id.clone(),
                name: name.clone(),
                input: input.clone(),
            }),
            _ => None,
        };
        Some((Item::Line(parsed), call))
    }

    fn too_long(&self) -> Item {
        Item::TooLong
    }

    fn eof(&self) -> Item {
        Item::Eof
    }
}

/// Reads the CLI's stdout into the channel, waiting while it is full. A call is announced to
/// the route once its `tool_use` is queued, so the endpoint's request for it always comes after
/// it. A line over 4 MiB is [`Item::TooLong`]; a read error is an end.
pub(crate) async fn read_stdout<R: AsyncRead + Unpin>(
    stdout: R,
    tx: mpsc::Sender<Item>,
    route: Arc<Route>,
    parser: Parser,
) {
    shared::read_stdout(stdout, tx, &route.seen, Stream(parser)).await;
}

/// Logs the CLI's stderr, credential removed, and keeps its last bytes for a failure's message.
/// The credential is only in the CLI's environment; it is removed in case the CLI ever prints
/// it, also when it straddles two reads ([`shared::keep_lines`]).
pub(crate) async fn keep_stderr<R: AsyncRead + Unpin>(
    source: R,
    tail: Arc<Mutex<Vec<u8>>>,
    credential: String,
) {
    shared::keep_lines("gemini", source, &tail, &credential).await;
}
