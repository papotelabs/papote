//! One segment: one `codex exec --json` process, from its start to its `turn.completed` line.
//! Its stdout is read line by line into the segment's bounded channel ([`CHANNEL`]); the
//! endpoint's calls join them there, after the `mcp_tool_call` they answer. [`Steps`] turns
//! what comes into Papote's events. Dropping the segment kills the process tree, closes its
//! route (held calls end) and deletes its instructions file; the provider's registry
//! ([`crate::running`]) can kill the tree before that, at a conversation's purge.
//!
//! The CLI reads its prompt to the end of stdin, so it takes no message while it runs: the
//! person's messages sent meanwhile wait for the next segment (no inbox).

use crate::Shared;
use crate::command::{Setup, allowed_env, is_batch, resume_id, segment_spec};
use crate::mcp::{Endpoint, Route};
use crate::output::{keep_stderr, read_stdout, write_prompt};
use crate::parse::{Parsed, Parser, classify};
use crate::running::Tree;
use crate::steps::{Out, Steps};
use async_trait::async_trait;
use papote_core::outside::{SegmentEvent, SegmentRequest, SegmentStream, ToolRequest};
use papote_core::provider::{ProviderError, ProviderErrorKind};
use papote_process::spawn;
use papote_provider_cli_common::memory::Watch;
use papote_provider_cli_common::slots::Slot;
use std::collections::VecDeque;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::sync::mpsc;
use tokio::task::JoinHandle;

/// The items the channel holds before the reading of stdout and the endpoint's calls wait for
/// the engine.
pub(crate) const CHANNEL: usize = 256;

/// How long a segment whose stdout ended waits for the end of its stderr, to quote it.
const STDERR_WAIT: Duration = Duration::from_millis(500);

/// Words of the CLI's complaint about a thread to resume that it does not have (lowercase).
const LOST_SESSION: &[&str] = &[
    "no rollout found",
    "no saved session",
    "session not found",
    "thread not found",
    "conversation not found",
    "could not find session",
];

/// What reaches the segment's stream.
pub(crate) enum Item {
    /// What a stdout line said.
    Line(Parsed),
    /// A call from the endpoint.
    Request(ToolRequest),
    /// A stdout line was over the limit.
    TooLong,
    /// The process tree holds this many bytes, over the memory cap
    /// ([`papote_provider_cli_common::memory`]).
    OverMemory(u64),
    /// Stdout ended.
    Eof,
}

/// A running segment.
pub(crate) struct Segment {
    tree: Tree,
    rx: mpsc::Receiver<Item>,
    endpoint: Arc<Endpoint>,
    route: Arc<Route>,
    run: String,
    /// The instructions file, deleted with the segment.
    instructions: PathBuf,
    stderr: Arc<Mutex<Vec<u8>>>,
    stderr_task: Option<JoinHandle<()>>,
    tasks: Vec<JoinHandle<()>>,
    steps: Steps,
    pending: VecDeque<Result<SegmentEvent, ProviderError>>,
    over: bool,
    /// It resumes a thread: an early end that says the thread is gone is
    /// [`SegmentEvent::SessionLost`].
    resuming: bool,
    start_timeout: Duration,
    idle_timeout: Duration,
    /// The memory cap and what was read of the process tree.
    memory: Watch<Item>,
    /// The conversation's process slot, freed with the segment.
    _slot: Slot,
}

fn unavailable(message: impl Into<String>) -> ProviderError {
    ProviderError::new(ProviderErrorKind::Unavailable, message)
}

/// Starts a segment: the endpoint's route and the instructions file, then the process, the
/// prompt on its stdin.
pub(crate) async fn start(
    shared: &Shared,
    request: SegmentRequest,
) -> Result<Segment, ProviderError> {
    let Some(program) = shared.config.program.clone() else {
        return Err(unavailable(
            "codex was not found: install Codex CLI (`npm install -g @openai/codex`), sign in \
             once with `codex login`, then press Detect in Settings › Providers & models",
        ));
    };
    if is_batch(&program) {
        return Err(unavailable(format!(
            "{} is a batch launcher, which Papote does not start: set PAPOTE_CODEX_PATH to \
             codex.exe",
            program.display()
        )));
    }
    let slot = shared
        .slots
        .acquire(&request.conversation, request.limits.max_processes)
        .await;
    let run = request.run.to_string();
    // Registered before the sweep, so the sweep leaves this segment's files alone.
    let tree = shared.running.add_run(request.conversation.clone(), &run);
    shared.sweep_once().await;
    let endpoint = shared.endpoint().await?;
    let runs = crate::runs_dir(&shared.config.data_dir);
    let folder = match &request.working_folder {
        Some(f) => PathBuf::from(f),
        None => shared.config.data_dir.join("codex").join("home"),
    };
    // Instructions hold no secret: a file in the app's folder, deleted with the segment.
    let instructions = runs.join(format!("{run}.instructions.md"));
    let written = async {
        tokio::fs::create_dir_all(&runs).await?;
        if request.working_folder.is_none() {
            tokio::fs::create_dir_all(&folder).await?;
        }
        tokio::fs::write(&instructions, &request.system).await
    };
    written.await.map_err(|e| {
        unavailable(format!(
            "Codex CLI's instructions could not be written: {e}"
        ))
    })?;

    let credential = crate::random_hex(32)
        .ok_or_else(|| unavailable("the OS gave no random bytes for a credential"))?;
    let prefix = format!("codex-{}-", crate::random_hex(6).unwrap_or_default());
    let (tx, rx) = mpsc::channel(CHANNEL);
    let route = endpoint.register(&run, credential.clone(), request.tools.clone(), tx.clone());
    let env = allowed_env(std::env::vars_os());
    let spec = segment_spec(
        &request,
        &Setup {
            program: &program,
            port: endpoint.port(),
            run: &run,
            instructions: &instructions,
            folder: &folder,
            env: &env,
            credential: &credential,
        },
    );
    let resumed = resume_id(&request.session);
    let mut segment = Segment {
        tree,
        rx,
        endpoint,
        route: route.clone(),
        run,
        instructions,
        stderr: Arc::default(),
        stderr_task: None,
        tasks: Vec::new(),
        steps: Steps::new(&request.model, resumed),
        pending: VecDeque::new(),
        over: false,
        resuming: resumed.is_some(),
        start_timeout: request.limits.start_timeout,
        idle_timeout: request.limits.idle_timeout,
        memory: Watch::new("Codex CLI", request.limits.max_memory, Item::OverMemory),
        _slot: slot,
    };
    let mut child = spawn(&spec).map_err(|e| unavailable(e.to_string()))?;
    let (Some(stdin), Some(stdout), Some(stderr)) =
        (child.take_stdin(), child.take_stdout(), child.take_stderr())
    else {
        return Err(unavailable("a pipe to codex is missing"));
    };
    let meter = child.memory_meter();
    segment.tree.hold(child);
    let watching = segment.memory.start(meter, tx.clone());
    segment.tasks.push(watching);
    let parser = Parser::new(
        request.tools.iter().map(|t| t.name.clone()).collect(),
        prefix,
    );
    segment
        .tasks
        .push(tokio::spawn(write_prompt(stdin, request.prompt)));
    segment
        .tasks
        .push(tokio::spawn(read_stdout(stdout, tx, route, parser)));
    segment.stderr_task = Some(tokio::spawn(keep_stderr(
        stderr,
        segment.stderr.clone(),
        credential,
    )));
    Ok(segment)
}

impl Segment {
    fn stderr_text(&self) -> String {
        let kept = self.stderr.lock().unwrap_or_else(|p| p.into_inner());
        String::from_utf8_lossy(&kept).trim().to_owned()
    }

    fn stderr_tail(&self) -> String {
        let text = self.stderr_text();
        if text.is_empty() {
            text
        } else {
            format!(": {text}")
        }
    }

    /// Takes what `item` says into the pending events.
    async fn take(&mut self, item: Option<Item>) {
        match item {
            Some(Item::Line(parsed)) => {
                let outs = self.steps.on_parsed(parsed);
                self.queue(outs);
            }
            Some(Item::Request(request)) => {
                let outs = self.steps.before_request(&request.call_id);
                self.queue(outs);
                self.pending
                    .push_back(Ok(SegmentEvent::ToolRequest(request)));
            }
            Some(Item::TooLong) => {
                let e = ProviderError::new(
                    ProviderErrorKind::Other,
                    "a line of codex's output is over 4 MiB",
                );
                self.pending.push_back(Err(e));
            }
            Some(Item::OverMemory(used)) => self.over_memory(used).await,
            None | Some(Item::Eof) => {
                let end = self.ended_early().await;
                self.pending.push_back(end);
            }
        }
    }

    /// The tree holds `used` bytes, over the cap: it is killed, whatever it was doing.
    async fn over_memory(&mut self, used: u64) {
        eprintln!(
            "papote-server: codex segment of {} killed at {} MiB",
            self.run,
            used / (1024 * 1024)
        );
        if let Some(mut child) = self.tree.take() {
            let _ = child.kill().await;
        }
        let failure = self.memory.failure();
        self.pending.push_back(Err(failure));
    }

    fn queue(&mut self, outs: Vec<Out>) {
        for out in outs {
            self.pending.push_back(match out {
                Out::Event(event) => Ok(event),
                Out::Fail(mut e) => {
                    if e.kind == ProviderErrorKind::Unavailable {
                        e.message.push_str(&self.stderr_tail());
                    }
                    Err(e)
                }
            });
        }
    }

    /// Stdout ended before the turn did: the thread to resume is gone, or the run failed (its
    /// last stream error or its stderr says why: no sign-in, a bad flag, a crash).
    async fn ended_early(&mut self) -> Result<SegmentEvent, ProviderError> {
        // On Windows maybe at the Job object's memory cap, which then names the cause.
        if self.memory.reached() {
            return Err(self.memory.failure());
        }
        if let Some(reading) = self.stderr_task.as_mut() {
            let _ = tokio::time::timeout(STDERR_WAIT, reading).await;
        }
        ended_early(
            self.resuming,
            self.steps.started,
            self.steps.last_error.as_deref(),
            &self.stderr_text(),
        )
    }

    /// How long the next item may take: the idle timeout once the CLI has started, else the
    /// start timeout.
    fn wait_limit(&self) -> Duration {
        if self.steps.started {
            self.idle_timeout
        } else {
            self.start_timeout
        }
    }
}

/// What a run whose stdout ended before its turn did reports: [`SegmentEvent::SessionLost`]
/// when it resumed a thread, never started, and its stderr says the thread is gone; else a
/// failure, in the words of its last stream error or of its stderr.
pub(crate) fn ended_early(
    resuming: bool,
    started: bool,
    last_error: Option<&str>,
    stderr: &str,
) -> Result<SegmentEvent, ProviderError> {
    let lower = stderr.to_ascii_lowercase();
    if resuming && !started && LOST_SESSION.iter().any(|w| lower.contains(w)) {
        return Ok(SegmentEvent::SessionLost);
    }
    let words = last_error.unwrap_or(stderr);
    let mut e = classify(words);
    if e.kind == ProviderErrorKind::Other {
        e.kind = ProviderErrorKind::Unavailable;
    }
    e.message = if words.is_empty() {
        "Codex CLI ended without a result".to_owned()
    } else {
        format!("Codex CLI ended without a result: {words}")
    };
    Err(e)
}

#[async_trait]
impl SegmentStream for Segment {
    async fn next_event(&mut self) -> Option<Result<SegmentEvent, ProviderError>> {
        loop {
            if let Some(next) = self.pending.pop_front() {
                let ends = matches!(
                    next,
                    Err(_) | Ok(SegmentEvent::Finished | SegmentEvent::SessionLost)
                );
                if ends {
                    self.over = true;
                    self.pending.clear();
                }
                return Some(next);
            }
            if self.over {
                return None;
            }
            // Over the cap: first, whatever waits in the channel.
            if let Some(used) = self.memory.tripped() {
                self.over_memory(used).await;
                continue;
            }
            let limit = self.wait_limit();
            match tokio::time::timeout(limit, self.rx.recv()).await {
                Ok(item) => self.take(item).await,
                // A Papote tool call may run long (a build): that is not the CLI idling.
                Err(_) if self.steps.started && self.route.in_flight() > 0 => {}
                Err(_) => {
                    let said = if self.steps.started {
                        format!("Codex CLI was silent for {} s", limit.as_secs())
                    } else {
                        format!("Codex CLI did not start within {} s", limit.as_secs())
                    };
                    let tail = self.stderr_tail();
                    self.pending
                        .push_back(Err(unavailable(format!("{said}{tail}"))));
                }
            }
        }
    }
}

impl Drop for Segment {
    fn drop(&mut self) {
        // The tree first, so a call held on the route never reaches a live codex.
        self.tree.kill();
        for task in self.tasks.iter().chain(&self.stderr_task) {
            task.abort();
        }
        self.endpoint.unregister(&self.run, &self.route);
        // A small file in the app's own folder; it holds no secret.
        let _ = std::fs::remove_file(&self.instructions);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_resumed_thread_the_cli_lost_is_a_lost_session_before_it_starts_only() {
        let said = "Error: no rollout found for thread id 0199a213";
        assert!(matches!(
            ended_early(true, false, None, said),
            Ok(SegmentEvent::SessionLost)
        ));
        let Err(e) = ended_early(true, true, None, said) else {
            panic!("a started thread is not lost");
        };
        assert_eq!(e.kind, ProviderErrorKind::Unavailable);
        let Err(e) = ended_early(false, false, None, said) else {
            panic!("a new thread is not lost");
        };
        assert!(e.message.contains("no rollout found"), "{}", e.message);
    }

    #[test]
    fn an_early_end_says_the_last_stream_error_else_stderr() {
        let Err(e) = ended_early(false, true, Some("You've hit your usage limit."), "noise") else {
            panic!("a failure");
        };
        assert_eq!(e.kind, ProviderErrorKind::RateLimit);
        assert_eq!(
            e.message,
            "Codex CLI ended without a result: You've hit your usage limit."
        );
        let Err(e) = ended_early(false, false, None, "Error: Not logged in") else {
            panic!("a failure");
        };
        assert_eq!(e.kind, ProviderErrorKind::Authentication);
        let Err(e) = ended_early(false, false, None, "") else {
            panic!("a failure");
        };
        assert_eq!(
            (e.kind, e.message.as_str()),
            (
                ProviderErrorKind::Unavailable,
                "Codex CLI ended without a result"
            )
        );
    }
}
