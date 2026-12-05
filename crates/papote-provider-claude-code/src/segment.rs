//! One segment: one `claude -p` process, from its start to its end (wiki: Claude Code provider
//! › Lifecycle). Its stdout is read line by line into [`Parsed`] events; the endpoint's calls
//! join them on the same channel, after the `tool_use` they answer. Dropping the segment kills
//! the process tree, closes its route (held calls end) and deletes its MCP config.

use crate::Shared;
use crate::command::{INLINE_SYSTEM_MAX, Setup, allowed_env, mcp_config, segment_spec};
use crate::input::stdin_bytes;
use crate::mcp::{Endpoint, Route};
use crate::parse::{Parsed, Parser};
use crate::slots::Slot;
use async_trait::async_trait;
use papote_core::outside::{SegmentEvent, SegmentRequest, SegmentStream, ToolRequest};
use papote_core::provider::{ProviderError, ProviderErrorKind, ProviderEvent};
use papote_process::{ChildStderr, ChildStdout, Supervised, spawn};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use tokio::io::{AsyncBufRead, AsyncBufReadExt, AsyncRead, AsyncReadExt, AsyncWriteExt, BufReader};
use tokio::sync::mpsc;
use tokio::task::JoinHandle;

/// The longest stdout line read; a longer one ends the segment.
const MAX_LINE: usize = 4 * 1024 * 1024;

/// How much of stderr is kept for a failure's message.
const STDERR_TAIL: usize = 8 * 1024;

/// The most of stderr read at once: a line with no end is cut into pieces this long.
const MAX_STDERR_LINE: u64 = 8 * 1024;

/// How long the segment waits, after a good result, for the `prompt_suggestion` that may
/// follow it (`claude` asks the model once more) before the turn ends without one.
const SUGGESTION_WAIT: Duration = Duration::from_secs(10);

/// What reaches the segment's stream.
pub(crate) enum Item {
    /// What a stdout line said.
    Parsed(Parsed),
    /// A call from the endpoint.
    Request(ToolRequest),
    /// Stdout ended.
    Eof,
}

/// A running segment.
pub(crate) struct Segment {
    /// Taken in `drop`, to be killed before the route closes.
    child: Option<Supervised>,
    rx: mpsc::UnboundedReceiver<Item>,
    endpoint: Arc<Endpoint>,
    route: Arc<Route>,
    run: String,
    config_file: PathBuf,
    system_file: Option<PathBuf>,
    stderr: Arc<Mutex<Vec<u8>>>,
    tasks: Vec<JoinHandle<()>>,
    started: bool,
    over: bool,
    /// A good result came: what follows is only a suggestion, then [`SegmentEvent::Finished`].
    done: bool,
    /// The suggestion was given: the next event is [`SegmentEvent::Finished`].
    finish_next: bool,
    start_timeout: Duration,
    idle_timeout: Duration,
    _slot: Slot,
}

/// Starts a segment: the endpoint's route, the MCP config, then the process, the prompt (and
/// the new message's images) on its stdin.
pub(crate) async fn start(
    shared: &Shared,
    request: SegmentRequest,
) -> Result<Segment, ProviderError> {
    let unavailable = |m: String| ProviderError::new(ProviderErrorKind::Unavailable, m);
    let Some(program) = shared.config.program.clone() else {
        return Err(unavailable(
            "claude was not found: install Claude Code and run `claude auth login`, then \
             press Detect in Settings › Providers & models"
                .into(),
        ));
    };
    let slot = shared.slots.acquire(request.limits.max_processes).await;
    let endpoint = shared.endpoint().await?;
    let run = request.run.to_string();
    let root = shared.config.data_dir.join("claude-code");
    let folder = match &request.working_folder {
        Some(f) => PathBuf::from(f),
        None => root.join("home"),
    };
    let config_dir = root.join("mcp");
    let tmp = crate::tmp::folder(&shared.config.data_dir, &request.conversation);
    let config_file = config_dir.join(format!("{run}.json"));
    // Instructions hold no secret: a file in the app's folder, deleted with the config.
    let system_file = (request.system.len() > INLINE_SYSTEM_MAX)
        .then(|| config_dir.join(format!("{run}.prompt.txt")));
    let config = mcp_config(endpoint.port(), &run).to_string();
    let prepared = async {
        tokio::fs::create_dir_all(&config_dir).await?;
        tokio::fs::create_dir_all(&tmp).await?;
        if request.working_folder.is_none() {
            tokio::fs::create_dir_all(&folder).await?;
        }
        if let Some(file) = &system_file {
            tokio::fs::write(file, &request.system).await?;
        }
        tokio::fs::write(&config_file, config).await
    };
    prepared
        .await
        .map_err(|e| unavailable(format!("Claude Code's files could not be written: {e}")))?;

    let credential = crate::random_hex(32)
        .ok_or_else(|| unavailable("the OS gave no random bytes for a credential".into()))?;
    let (tx, rx) = mpsc::unbounded_channel();
    let route = endpoint.register(&run, credential.clone(), request.tools.clone(), tx.clone());
    let env = allowed_env(std::env::vars_os());
    let spec = segment_spec(
        &request,
        &Setup {
            program: &program,
            mcp_config: &config_file,
            system_file: system_file.as_deref(),
            folder: &folder,
            tmp: &tmp,
            env: &env,
            credential: &credential,
        },
    );
    let mut segment = Segment {
        child: None,
        rx,
        endpoint,
        route: route.clone(),
        run,
        config_file,
        system_file,
        stderr: Arc::default(),
        tasks: Vec::new(),
        started: false,
        over: false,
        done: false,
        finish_next: false,
        start_timeout: request.limits.start_timeout,
        idle_timeout: request.limits.idle_timeout,
        _slot: slot,
    };
    let mut child = spawn(&spec).map_err(|e| unavailable(e.to_string()))?;
    let (Some(mut stdin), Some(stdout), Some(stderr)) =
        (child.take_stdin(), child.take_stdout(), child.take_stderr())
    else {
        return Err(unavailable("a pipe to claude is missing".into()));
    };
    segment.child = Some(child);
    let input = stdin_bytes(request.prompt, &request.images);
    segment.tasks.push(tokio::spawn(async move {
        // `-p` reads stdin to its end; closing it (on drop) says the prompt is whole. With
        // stream-json input too: one line, then the end, and the process ends with its answer.
        let _ = stdin.write_all(&input).await;
        let _ = stdin.shutdown().await;
    }));
    segment
        .tasks
        .push(tokio::spawn(read_stdout(stdout, tx, route)));
    segment.tasks.push(tokio::spawn(keep_stderr(
        stderr,
        segment.stderr.clone(),
        credential,
    )));
    Ok(segment)
}

async fn read_stdout(stdout: ChildStdout, tx: mpsc::UnboundedSender<Item>, route: Arc<Route>) {
    let mut reader = BufReader::new(stdout);
    let mut parser = Parser::default();
    loop {
        let line = match read_line(&mut reader).await {
            Ok(Some(line)) => line,
            Ok(None) | Err(_) => break,
        };
        let text = String::from_utf8_lossy(&line);
        let Some(now) = unix_now() else { break };
        for parsed in parser.feed(&text, now) {
            if let Parsed::Model(ProviderEvent::ToolCall { id, .. }) = &parsed {
                route.seen.add(id);
            }
            if tx.send(Item::Parsed(parsed)).is_err() {
                return;
            }
        }
    }
    let _ = tx.send(Item::Eof);
}

/// One line without its end; `None` at the end of the stream. A line over [`MAX_LINE`] is an
/// error.
async fn read_line<R: AsyncBufRead + Unpin>(r: &mut R) -> std::io::Result<Option<Vec<u8>>> {
    let mut line = Vec::new();
    loop {
        let buf = r.fill_buf().await?;
        if buf.is_empty() {
            return Ok((!line.is_empty()).then_some(line));
        }
        let (taken, done) = match buf.iter().position(|b| *b == b'\n') {
            Some(i) => (i + 1, true),
            None => (buf.len(), false),
        };
        line.extend_from_slice(&buf[..taken]);
        r.consume(taken);
        if line.len() > MAX_LINE {
            return Err(std::io::Error::other(
                "a line of claude's output is too long",
            ));
        }
        if done {
            while matches!(line.last(), Some(b'\n' | b'\r')) {
                line.pop();
            }
            return Ok(Some(line));
        }
    }
}

/// Logs claude's stderr, credential removed, and keeps its last [`STDERR_TAIL`] bytes.
async fn keep_stderr(stderr: ChildStderr, tail: Arc<Mutex<Vec<u8>>>, credential: String) {
    keep_lines(stderr, &tail, &credential).await;
}

/// Reads `source` in pieces of at most [`MAX_STDERR_LINE`] bytes (up to a newline), so a
/// stream with no newline cannot grow the buffer without end: a longer line is logged and kept
/// as several.
async fn keep_lines<R: AsyncRead + Unpin>(source: R, tail: &Mutex<Vec<u8>>, credential: &str) {
    let mut reader = BufReader::new(source);
    let mut buf = Vec::new();
    loop {
        buf.clear();
        match (&mut reader)
            .take(MAX_STDERR_LINE)
            .read_until(b'\n', &mut buf)
            .await
        {
            Ok(0) | Err(_) => return,
            Ok(_) => {}
        }
        let line = String::from_utf8_lossy(&buf);
        let line = line.trim_end_matches(['\n', '\r']);
        let line = if credential.is_empty() {
            line.to_owned()
        } else {
            line.replace(credential, "<credential>")
        };
        eprintln!("papote-server: claude: {line}");
        let mut kept = tail.lock().unwrap_or_else(|p| p.into_inner());
        kept.extend_from_slice(line.as_bytes());
        kept.push(b'\n');
        let extra = kept.len().saturating_sub(STDERR_TAIL);
        kept.drain(..extra);
    }
}

fn unix_now() -> Option<u64> {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .ok()
        .map(|d| d.as_secs())
}

impl Segment {
    fn stderr_tail(&self) -> String {
        let kept = self.stderr.lock().unwrap_or_else(|p| p.into_inner());
        let text = String::from_utf8_lossy(&kept).trim().to_owned();
        if text.is_empty() {
            String::new()
        } else {
            format!(": {text}")
        }
    }

    fn finish(&mut self) -> Option<Result<SegmentEvent, ProviderError>> {
        self.over = true;
        Some(Ok(SegmentEvent::Finished))
    }

    fn end(&mut self, error: ProviderError) -> Option<Result<SegmentEvent, ProviderError>> {
        self.over = true;
        Some(Err(error))
    }
}

/// What `next_event` does instead of turning a parsed line into an event.
enum Step {
    /// Answers this.
    Answer(Option<Result<SegmentEvent, ProviderError>>),
    /// Reads again.
    Again,
}

impl Segment {
    /// How long the next line may take: a short wait for the suggestion after the result, the
    /// idle timeout once claude has started, else the start timeout.
    fn wait_limit(&self) -> Duration {
        if self.done {
            SUGGESTION_WAIT
        } else if self.started {
            self.idle_timeout
        } else {
            self.start_timeout
        }
    }

    /// The next parsed line, or what to do instead: the end of the turn, a failure, a tool
    /// request, or another read when a Papote tool call is still running.
    async fn read(&mut self) -> Result<Parsed, Step> {
        let limit = self.wait_limit();
        match tokio::time::timeout(limit, self.rx.recv()).await {
            // After the result, no suggestion in time or none at all: the turn is over.
            Err(_) | Ok(None | Some(Item::Eof)) if self.done => Err(Step::Answer(self.finish())),
            // A Papote tool call may run long (a command): that is not claude idling.
            Err(_) if self.started && self.route.in_flight() > 0 => Err(Step::Again),
            Err(_) => Err(Step::Answer(self.silent(limit))),
            Ok(None | Some(Item::Eof)) => Err(Step::Answer(self.ended_early().await)),
            Ok(Some(Item::Request(r))) => Err(Step::Answer(Some(Ok(SegmentEvent::ToolRequest(r))))),
            Ok(Some(Item::Parsed(p))) => Ok(p),
        }
    }

    /// Claude said nothing within `limit`: it did not start, or went silent.
    fn silent(&mut self, limit: Duration) -> Option<Result<SegmentEvent, ProviderError>> {
        let said = if self.started {
            format!("Claude Code was silent for {} s", limit.as_secs())
        } else {
            format!("Claude Code did not start within {} s", limit.as_secs())
        };
        let tail = self.stderr_tail();
        self.end(unavailable(format!("{said}{tail}")))
    }

    /// Claude's output ended before its result.
    async fn ended_early(&mut self) -> Option<Result<SegmentEvent, ProviderError>> {
        // Let stderr's last lines arrive before they are quoted.
        tokio::time::sleep(Duration::from_millis(100)).await;
        let tail = self.stderr_tail();
        let said = format!("Claude Code ended without a result{tail}");
        self.end(unavailable(said))
    }

    /// The event of a parsed line, keeping the state it changes.
    fn event_of(&mut self, parsed: Parsed) -> Step {
        let event = match parsed {
            Parsed::Done { total_cost_usd } => {
                self.result_read(total_cost_usd);
                return Step::Again;
            }
            Parsed::Failed(e) => return Step::Answer(self.failed(e)),
            Parsed::Init { session_id, model } => {
                self.started = true;
                SegmentEvent::Started { session_id, model }
            }
            Parsed::StepStarted => SegmentEvent::StepStarted,
            Parsed::Model(e) => SegmentEvent::Model(e),
            Parsed::StepEnded => SegmentEvent::StepEnded,
            Parsed::AgentResult {
                call_id,
                content,
                is_error,
            } => SegmentEvent::ToolResult {
                call_id: papote_core::ids::ToolCallId(call_id),
                content,
                is_error,
            },
            Parsed::Notice(text) => SegmentEvent::Notice(text),
            Parsed::Plan(plan) => SegmentEvent::Plan(plan),
            Parsed::ContextWindow(window) => SegmentEvent::ContextWindow(window),
            Parsed::Suggestion(text) => {
                self.finish_next = self.done;
                SegmentEvent::Suggestion(text)
            }
            Parsed::SessionLost => {
                self.over = true;
                SegmentEvent::SessionLost
            }
            Parsed::BudgetReached => {
                self.over = true;
                SegmentEvent::BudgetReached
            }
        };
        Step::Answer(Some(Ok(event)))
    }

    /// The result line: `Finished` waits for the suggestion that may follow. Claude's own cost
    /// is logged, not used.
    fn result_read(&mut self, total_cost_usd: Option<f64>) {
        if let Some(cost) = total_cost_usd {
            eprintln!(
                "papote-server: claude-code segment of {} done; claude's own \
                 figure ${cost:.4} at list price (not used)",
                self.run
            );
        }
        self.done = true;
    }

    /// A failure claude reported; an unavailable one quotes stderr's last lines.
    fn failed(&mut self, mut e: ProviderError) -> Option<Result<SegmentEvent, ProviderError>> {
        if e.kind == ProviderErrorKind::Unavailable {
            e.message.push_str(&self.stderr_tail());
        }
        self.end(e)
    }
}

#[async_trait]
impl SegmentStream for Segment {
    async fn next_event(&mut self) -> Option<Result<SegmentEvent, ProviderError>> {
        loop {
            if self.over {
                return None;
            }
            if self.finish_next {
                return self.finish();
            }
            let step = match self.read().await {
                Ok(parsed) => self.event_of(parsed),
                Err(step) => step,
            };
            match step {
                Step::Answer(answer) => return answer,
                Step::Again => continue,
            }
        }
    }
}

fn unavailable(message: String) -> ProviderError {
    ProviderError::new(ProviderErrorKind::Unavailable, message)
}

impl Drop for Segment {
    fn drop(&mut self) {
        // The tree first, so a call held on the route never reaches a live claude.
        drop(self.child.take());
        for task in &self.tasks {
            task.abort();
        }
        self.endpoint.unregister(&self.run, &self.route);
        // A small file in the app's own folder; it holds no secret.
        let _ = std::fs::remove_file(&self.config_file);
        if let Some(file) = &self.system_file {
            let _ = std::fs::remove_file(file);
        }
    }
}

#[cfg(test)]
#[path = "segment_tests.rs"]
mod tests;
