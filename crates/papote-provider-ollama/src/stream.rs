//! The streamed answer of `/api/chat`: one JSON object per line (NDJSON), each given to the
//! parser as a [`RawFrame`]'s data, after a first frame of Papote's own ([`CALL`]).
//!
//! The stream stops at the line that says `"done": true`, reading no further, so a server
//! that keeps the connection open after it does not hold the turn. That line's exact prompt
//! count raises the model's floor ([`crate::window`]) for the calls after it.

use crate::network::Models;
use crate::window;
use futures_util::StreamExt;
use futures_util::stream::BoxStream;
use papote_core::provider::{ProviderError, ProviderErrorKind, RawFrame, RawStream};
use serde_json::Value;
use std::sync::{Arc, Mutex, PoisonError};

/// The `event` of the frame the network gives before Ollama's lines: its data is
/// `{"input": <estimated input tokens>, "numCtx": <the size sent>, "capped": <the size is the
/// model's maximum>}`, so a call stopped before Ollama counts is charged at least the
/// estimate, and the parser can tell an answer that outgrew the size.
pub(crate) const CALL: &str = "papote-call";

/// The longest line kept: a line holds one token's text, or a whole tool call.
pub(crate) const MAX_LINE: usize = 4 * 1024 * 1024;

/// Splits bytes into lines, a line possibly cut across chunks (a chunk boundary inside a
/// line, or inside a character: `\n` is never part of a UTF-8 sequence).
#[derive(Debug, Default)]
pub(crate) struct LineDecoder {
    buffer: Vec<u8>,
    /// How far `buffer` is known to hold no `\n`.
    scanned: usize,
}

/// A line longer than [`MAX_LINE`].
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct LineTooLong;

impl LineDecoder {
    pub(crate) fn push(&mut self, bytes: &[u8]) {
        self.buffer.extend_from_slice(bytes);
    }

    /// The next whole line that is not blank, without its `\r\n`.
    pub(crate) fn next_line(&mut self) -> Result<Option<String>, LineTooLong> {
        loop {
            let Some(at) = self.buffer[self.scanned..].iter().position(|&b| b == b'\n') else {
                self.scanned = self.buffer.len();
                if self.buffer.len() > MAX_LINE {
                    return Err(LineTooLong);
                }
                return Ok(None);
            };
            let end = self.scanned + at;
            let line: Vec<u8> = self.buffer.drain(..=end).collect();
            self.scanned = 0;
            let text = String::from_utf8_lossy(&line[..end]).trim().to_owned();
            if !text.is_empty() {
                return Ok(Some(text));
            }
        }
    }

    /// What is left once the body ended: a last line with no `\n`, when not blank.
    pub(crate) fn finish(&mut self) -> Option<String> {
        let text = String::from_utf8_lossy(&std::mem::take(&mut self.buffer))
            .trim()
            .to_owned();
        self.scanned = 0;
        (!text.is_empty()).then_some(text)
    }
}

/// What the stream learns the model needs from Ollama's own count, for the calls after it.
pub(crate) struct Learn {
    pub(crate) models: Arc<Mutex<Models>>,
    pub(crate) model: String,
    /// The call's output cap: room the next call needs too.
    pub(crate) answer: u64,
    pub(crate) max: Option<u64>,
}

impl Learn {
    fn read_done(&self, line: &Value) {
        let Some(prompt) = line.get("prompt_eval_count").and_then(Value::as_u64) else {
            return;
        };
        let mut models = self.models.lock().unwrap_or_else(PoisonError::into_inner);
        let floor = models.floor.entry(self.model.clone()).or_default();
        *floor = window::num_ctx(prompt.saturating_add(self.answer), *floor, self.max);
    }
}

/// The lines of one answer.
pub(crate) struct NdjsonStream {
    body: BoxStream<'static, Result<bytes::Bytes, String>>,
    lines: LineDecoder,
    /// The body is over (or failed): only what the decoder holds is left.
    ended: bool,
    /// The `done` line was given: nothing more.
    done: bool,
    /// The frame to give before any line: [`CALL`].
    first: Option<RawFrame>,
    learn: Option<Learn>,
}

impl NdjsonStream {
    pub(crate) fn new(
        body: BoxStream<'static, Result<bytes::Bytes, String>>,
        first: RawFrame,
        learn: Option<Learn>,
    ) -> Self {
        Self {
            body,
            lines: LineDecoder::default(),
            ended: false,
            done: false,
            first: Some(first),
            learn,
        }
    }

    /// The line as a frame, noting the `done` one (and learning from its counts).
    fn give(&mut self, line: String) -> RawFrame {
        if let Ok(value) = serde_json::from_str::<Value>(&line)
            && value.get("done").and_then(Value::as_bool) == Some(true)
        {
            self.done = true;
            if let Some(learn) = &self.learn {
                learn.read_done(&value);
            }
        }
        RawFrame {
            event: None,
            data: line,
        }
    }

    fn fail(&mut self, message: String) -> Option<Result<RawFrame, ProviderError>> {
        self.ended = true;
        self.done = true;
        Some(Err(ProviderError::new(
            ProviderErrorKind::Unavailable,
            message,
        )))
    }
}

#[async_trait::async_trait]
impl RawStream for NdjsonStream {
    async fn next_frame(&mut self) -> Option<Result<RawFrame, ProviderError>> {
        if let Some(first) = self.first.take() {
            return Some(Ok(first));
        }
        loop {
            if self.done {
                return None;
            }
            match self.lines.next_line() {
                Ok(Some(line)) => return Some(Ok(self.give(line))),
                Ok(None) => {}
                Err(LineTooLong) => {
                    let mib = MAX_LINE / (1024 * 1024);
                    return self.fail(format!("a line of Ollama's answer is over {mib} MiB"));
                }
            }
            if self.ended {
                self.done = true;
                return self.lines.finish().map(|l| Ok(self.give(l)));
            }
            match self.body.next().await {
                Some(Ok(chunk)) => self.lines.push(&chunk),
                Some(Err(e)) => return self.fail(e),
                None => self.ended = true,
            }
        }
    }
}

#[cfg(test)]
#[path = "stream_tests.rs"]
mod tests;
