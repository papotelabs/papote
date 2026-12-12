//! One segment: one `claude -p` process, from its start to its end (wiki: Claude Code provider
//! › Lifecycle). Its stdout is read line by line into [`Parsed`] events; the endpoint's calls
//! join them on the same channel, after the `tool_use` they answer. The channel is bounded
//! ([`CHANNEL`]): when the engine falls behind, the reading of stdout waits, and `claude` with
//! it once the pipe is full. Dropping the segment kills the process tree, closes its route (held
//! calls end) and deletes its MCP config; the provider's registry ([`crate::running`]) can kill
//! the tree before that, at a conversation's purge.
//!
//! Its stdin stays open after the prompt: each message the person queues while it runs goes
//! there as another user line ([`Feed`], the segment's inbox), which `claude` reads after the
//! current tool results, in the same turn, and echoes on stdout (`--replay-user-messages`).
//! Stdin is closed at the result once every line written was echoed; with one still unread,
//! `claude` runs another turn for it and the segment reads on to that turn's result.

use crate::Shared;
use crate::command::{INLINE_SYSTEM_MAX, Setup, allowed_env, mcp_config, segment_spec};
use crate::input::user_line;
use crate::mcp::{Endpoint, Route};
use crate::memory::Watch;
use crate::output::{keep_stderr, read_stdout};
use crate::parse::Parsed;
use crate::running::Tree;
use crate::slots::Slot;
use async_trait::async_trait;
use papote_core::outside::{
    SegmentEvent, SegmentImage, SegmentInbox, SegmentRequest, SegmentStream, ToolRequest,
};
use papote_core::provider::{ProviderError, ProviderErrorKind};
use papote_process::spawn;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::io::{AsyncWrite, AsyncWriteExt};
use tokio::sync::mpsc;
use tokio::task::JoinHandle;

/// The items the segment's channel holds before the reading of stdout and the endpoint's calls
/// wait for the engine: a few hundred lines' worth of `claude`'s output.
pub(crate) const CHANNEL: usize = 256;

/// How long the segment waits, after a good result, for the `prompt_suggestion` that may
/// follow it (`claude` asks the model once more) before the turn ends without one.
const SUGGESTION_WAIT: Duration = Duration::from_secs(10);

/// How long a segment whose stdout ended waits for the end of its stderr, to quote it.
const STDERR_WAIT: Duration = Duration::from_millis(500);

/// What reaches the segment's stream.
pub(crate) enum Item {
    /// What a stdout line said.
    Parsed(Parsed),
    /// A call from the endpoint.
    Request(ToolRequest),
    /// Stdout ended.
    Eof,
    /// The process tree holds this many bytes, over the memory cap ([`crate::memory`]).
    OverMemory(u64),
}

/// A running segment.
pub(crate) struct Segment {
    /// Its process, registered by conversation; killed in `drop` before the route closes.
    tree: Tree,
    rx: mpsc::Receiver<Item>,
    endpoint: Arc<Endpoint>,
    route: Arc<Route>,
    run: String,
    config_file: PathBuf,
    system_file: Option<PathBuf>,
    stderr: Arc<Mutex<Vec<u8>>>,
    /// The reading of stderr, awaited (briefly) before its tail is quoted.
    stderr_task: Option<JoinHandle<()>>,
    tasks: Vec<JoinHandle<()>>,
    started: bool,
    over: bool,
    /// A good result came: what follows is only a suggestion, then [`SegmentEvent::Finished`].
    done: bool,
    /// The suggestion was given: the next event is [`SegmentEvent::Finished`].
    finish_next: bool,
    /// Where the lines of stdin go: the prompt's, then the person's queued messages.
    feed: Arc<Feed>,
    /// The messages handed to [`Segment::feed`] that `claude` echoed as read.
    echoed: usize,
    start_timeout: Duration,
    idle_timeout: Duration,
    memory: Watch,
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
    let slot = shared
        .slots
        .acquire(&request.conversation, request.limits.max_processes)
        .await;
    shared.sweep_once().await;
    let endpoint = shared.endpoint().await?;
    let run = request.run.to_string();
    let root = shared.config.data_dir.join("claude-code");
    let folder = match &request.working_folder {
        Some(f) => PathBuf::from(f),
        None => root.join("home"),
    };
    let config_dir = crate::files::mcp_dir(&shared.config.data_dir);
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
    let (tx, rx) = mpsc::channel(CHANNEL);
    let route = endpoint.register(&run, credential.clone(), request.tools.clone(), tx.clone());
    let (lines, to_stdin) = mpsc::unbounded_channel();
    // The receiver is alive: the first line is queued for the writer.
    let _ = lines.send(user_line(request.prompt.clone(), &request.images));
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
        tree: shared.running.add(request.conversation.clone()),
        rx,
        endpoint,
        route: route.clone(),
        run,
        config_file,
        system_file,
        stderr: Arc::default(),
        stderr_task: None,
        tasks: Vec::new(),
        started: false,
        over: false,
        done: false,
        finish_next: false,
        feed: Arc::new(Feed::new(lines)),
        echoed: 0,
        start_timeout: request.limits.start_timeout,
        idle_timeout: request.limits.idle_timeout,
        memory: Watch::new(request.limits.max_memory),
        _slot: slot,
    };
    let mut child = spawn(&spec).map_err(|e| unavailable(e.to_string()))?;
    let (Some(stdin), Some(stdout), Some(stderr)) =
        (child.take_stdin(), child.take_stdout(), child.take_stderr())
    else {
        return Err(unavailable("a pipe to claude is missing".into()));
    };
    let meter = child.memory_meter();
    segment.tree.hold(child);
    let watching = segment.memory.start(meter, tx.clone());
    segment.tasks.push(watching);
    segment
        .tasks
        .push(tokio::spawn(write_stdin(stdin, to_stdin)));
    segment
        .tasks
        .push(tokio::spawn(read_stdout(stdout, tx, route)));
    segment.stderr_task = Some(tokio::spawn(keep_stderr(
        stderr,
        segment.stderr.clone(),
        credential,
    )));
    Ok(segment)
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
        // Over the cap: first, whatever waits in the channel.
        if let Some(used) = self.memory.tripped() {
            return Err(Step::Answer(self.over_memory(used).await));
        }
        let limit = self.wait_limit();
        match tokio::time::timeout(limit, self.rx.recv()).await {
            // After the result, no suggestion in time or none at all: the turn is over.
            Err(_) | Ok(None | Some(Item::Eof)) if self.done => Err(Step::Answer(self.finish())),
            // A Papote tool call may run long (a command): that is not claude idling.
            Err(_) if self.started && self.route.in_flight() > 0 => Err(Step::Again),
            Err(_) => Err(Step::Answer(self.silent(limit))),
            Ok(None | Some(Item::Eof)) => Err(Step::Answer(self.ended_early().await)),
            Ok(Some(Item::OverMemory(used))) => Err(Step::Answer(self.over_memory(used).await)),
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

    /// The tree holds `used` bytes, over the cap: it is killed, whatever it was doing.
    async fn over_memory(&mut self, used: u64) -> Option<Result<SegmentEvent, ProviderError>> {
        eprintln!(
            "papote-server: claude-code segment of {} killed at {} MiB",
            self.run,
            used / (1024 * 1024)
        );
        if let Some(mut child) = self.tree.take() {
            let _ = child.kill().await;
        }
        let failure = self.memory.failure();
        self.end(failure)
    }

    /// Claude's output ended before its result: on Windows, maybe at the Job object's memory
    /// cap, which then names the cause.
    async fn ended_early(&mut self) -> Option<Result<SegmentEvent, ProviderError>> {
        if self.memory.reached() {
            let failure = self.memory.failure();
            return self.end(failure);
        }
        // Stderr's last lines, before they are quoted: it ends with the process, which ended
        // its stdout; a grandchild holding it open is not waited on past `STDERR_WAIT`.
        if let Some(reading) = self.stderr_task.as_mut() {
            let _ = tokio::time::timeout(STDERR_WAIT, reading).await;
        }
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
            Parsed::UserRead => {
                self.echoed += 1;
                SegmentEvent::UserMessageRead
            }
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

    /// The result line: `Finished` waits for the suggestion that may follow, once stdin is
    /// closed. With a message of the person written and not yet read, stdin stays open:
    /// `claude` reads it in another turn, whose result ends the segment. Claude's own cost is
    /// logged, not used.
    fn result_read(&mut self, total_cost_usd: Option<f64>) {
        if let Some(cost) = total_cost_usd {
            eprintln!(
                "papote-server: claude-code segment of {} done; claude's own \
                 figure ${cost:.4} at list price (not used)",
                self.run
            );
        }
        self.done = self.feed.close_if_read(self.echoed);
    }

    /// A failure claude reported; an unavailable one quotes stderr's last lines.
    fn failed(&mut self, mut e: ProviderError) -> Option<Result<SegmentEvent, ProviderError>> {
        if e.kind == ProviderErrorKind::Unavailable {
            e.message.push_str(&self.stderr_tail());
        }
        self.end(e)
    }
}

/// The lines of a segment's stdin: the prompt's, then each message the person queued while it
/// runs. Its sender is dropped, closing stdin, once `claude`'s result came and every message
/// written was read.
pub(crate) struct Feed(Mutex<FeedState>);

struct FeedState {
    /// To the writer of stdin; `None` once closed.
    lines: Option<mpsc::UnboundedSender<Vec<u8>>>,
    /// The person's messages written after the prompt.
    written: usize,
}

impl Feed {
    pub(crate) fn new(lines: mpsc::UnboundedSender<Vec<u8>>) -> Self {
        Self(Mutex::new(FeedState {
            lines: Some(lines),
            written: 0,
        }))
    }

    fn state(&self) -> std::sync::MutexGuard<'_, FeedState> {
        // The state stays whole even if a holder panicked.
        self.0.lock().unwrap_or_else(|p| p.into_inner())
    }

    /// Closes stdin when `echoed` covers every message written: whether it closed.
    fn close_if_read(&self, echoed: usize) -> bool {
        let mut state = self.state();
        if state.written > echoed {
            return false;
        }
        state.lines = None;
        true
    }
}

impl SegmentInbox for Feed {
    fn send(&self, text: String, images: Vec<SegmentImage>) -> Result<(), ProviderError> {
        let mut state = self.state();
        let Some(lines) = &state.lines else {
            return Err(unavailable(
                "Claude Code's segment is ending and takes no more messages".into(),
            ));
        };
        lines
            .send(user_line(text, &images))
            .map_err(|_| unavailable("Claude Code's input is closed".into()))?;
        state.written += 1;
        Ok(())
    }
}

/// Writes each line of `lines` on `claude`'s stdin, in order, then closes stdin once the
/// segment drops the sender: `-p` ends after its result only once its input has ended.
async fn write_stdin<W: AsyncWrite + Unpin>(
    mut stdin: W,
    mut lines: mpsc::UnboundedReceiver<Vec<u8>>,
) {
    while let Some(line) = lines.recv().await {
        if stdin.write_all(&line).await.is_err() || stdin.flush().await.is_err() {
            return;
        }
    }
    let _ = stdin.shutdown().await;
}

#[async_trait]
impl SegmentStream for Segment {
    fn inbox(&self) -> Option<Arc<dyn SegmentInbox>> {
        Some(self.feed.clone())
    }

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
        self.tree.kill();
        for task in self.tasks.iter().chain(&self.stderr_task) {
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

#[cfg(test)]
#[path = "segment_slot_tests.rs"]
mod slot_tests;
