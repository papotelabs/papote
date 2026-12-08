//! Starting a session and the tasks that keep it: one reads the output and applies it, one
//! owns the PTY (exit, resize, hang-up, kill), one writes the session's answers to queries.

use super::access::{Rules, Share};
use super::flow::{Flow, gate};
use super::gather::Chunks;
use super::handle::{Session, clean_name};
use super::log::LineLog;
use super::ring::ByteRing;
use super::seats::Seats;
use super::{
    Answerer, Limits, NewSession, SessionError, SessionEvent, SessionState, TerminalSessionId,
};
use crate::emulator::Emulator;
use crate::profiles::session_env;
use papote_core::process_owners::Registration;
use papote_process::Spec;
use papote_process::pty::{Pty, PtySize, PtyWriter};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};
use tokio::io::{AsyncRead, AsyncWriteExt};
use tokio::sync::{broadcast, mpsc, oneshot, watch};

/// How long a hung-up program has to leave before its tree is killed (wiki: Terminal plugin,
/// The Terminal tab, Close).
pub(crate) const HANGUP_GRACE: Duration = Duration::from_secs(3);

/// How long, once the program has exited, its last output may take to arrive. On Unix a
/// background process still holding the terminal keeps the output open: the session is
/// ended anyway after this.
const EXIT_DRAIN: Duration = Duration::from_secs(1);

/// The longest the last output is waited for once the program has exited, however long flow
/// control holds the reader: a window that never acks again (a background tab) must not leave
/// a session that has ended shown as running. What is read after it comes after the end.
const DRAIN_MAX: Duration = Duration::from_secs(30);

/// The most bytes read, and so sent as one event, at a time: a `pty.data` chunk's maximum. A
/// replay is cut in pieces of this size too, which flow control counts as messages
/// (`flow.rs`).
pub const CHUNK_BYTES: usize = 64 * 1024;

/// Events a slow receiver may fall behind by before it lags: 64 chunks, at most 4 MiB.
const EVENT_CAPACITY: usize = 64;

/// What the tasks and the handles share.
pub(crate) struct Shared {
    state: Mutex<State>,
    pub(crate) events: broadcast::Sender<SessionEvent>,
    /// The terminal's input; the session's answers and the handles' writes take turns on it.
    pub(crate) writer: tokio::sync::Mutex<Option<PtyWriter>>,
    /// `Some(exit code)` once the program has exited and its output has been read.
    pub(crate) ended: watch::Sender<Option<Option<i32>>>,
    /// `true` while a widget is too far behind: the reader stops reading (`flow.rs`).
    pub(crate) pause: watch::Sender<bool>,
}

/// What the output changes, under one lock so that the screen, the ring, the log and the
/// events always agree on where they are.
pub(crate) struct State {
    pub(crate) emulator: Emulator,
    pub(crate) ring: ByteRing,
    pub(crate) log: LineLog,
    pub(crate) status: SessionState,
    pub(crate) name: Option<String>,
    pub(crate) answerer: Answerer,
    pub(crate) last_output: Option<Instant>,
    /// The share, the take-overs and who typed.
    pub(crate) control: Rules,
    /// The widgets showing it.
    pub(crate) seats: Seats,
    /// How far behind each seat is, which stops the reader.
    pub(crate) flow: Flow,
}

/// A rule checked again by the task that owns the PTY, right before it acts: what was
/// allowed when asked may not be when the request's turn comes (a take-over, a hold taken by
/// another window meanwhile).
pub(crate) type Allowed = Box<dyn FnOnce() -> Result<(), SessionError> + Send>;

/// What the handles ask of the task that owns the PTY.
pub(crate) enum Control {
    Resize(PtySize, Allowed, oneshot::Sender<Result<(), SessionError>>),
    HangUp,
    Kill(oneshot::Sender<()>),
}

impl Shared {
    pub(crate) fn new(state: State) -> Self {
        Self {
            state: Mutex::new(state),
            events: broadcast::channel(EVENT_CAPACITY).0,
            writer: tokio::sync::Mutex::new(None),
            ended: watch::channel(None).0,
            pause: watch::channel(false).0,
        }
    }

    pub(crate) fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(|p| p.into_inner())
    }

    /// Applies a chunk of output everywhere and announces it. Gives the answers the program
    /// is owed, when the session is the one to give them.
    pub(crate) fn output(&self, chunk: &[u8]) -> Vec<u8> {
        let mut state = self.lock();
        state.emulator.feed(chunk);
        let seq = state.ring.end();
        state.ring.push(chunk);
        state.log.push(chunk);
        let end = state.ring.end();
        state.flow.output(end);
        gate(self, &state);
        state.last_output = Some(Instant::now());
        // Always taken, so answers owed while a widget answered are not given later.
        let replies = state.emulator.take_replies();
        // No receiver is no error: nobody is attached.
        let _ = self.events.send(SessionEvent::Output {
            seq,
            bytes: chunk.into(),
        });
        match state.answerer {
            Answerer::Session => replies,
            Answerer::Widget => Vec::new(),
        }
    }

    /// Marks the program ended, after its output.
    pub(crate) fn finish(&self, exit_code: Option<i32>) {
        let mut state = self.lock();
        state.status = SessionState::Ended { exit_code };
        // A share ends with the program: a restarted session is shared anew.
        state.control.share = Share::None;
        let _ = self.events.send(SessionEvent::Ended { exit_code });
        self.ended.send_replace(Some(exit_code));
    }
}

impl State {
    pub(crate) fn new(new: &NewSession, limits: Limits) -> Self {
        Self {
            emulator: Emulator::new(new.size, limits.scrollback_lines),
            ring: ByteRing::new(limits.replay_bytes),
            log: LineLog::new(limits.log_lines),
            status: SessionState::Running,
            name: clean_name(new.name.as_deref()),
            answerer: Answerer::Session,
            last_output: None,
            control: Rules::new(new.share),
            seats: Seats::default(),
            flow: Flow::default(),
        }
    }
}

/// Starts `new`'s program on a PTY and the session's tasks. `owned` registers the program's
/// pid in the process owners; the row is kept until the program has exited.
pub(crate) async fn start(
    id: TerminalSessionId,
    new: NewSession,
    limits: Limits,
    owned: impl FnOnce(Option<u32>) -> Registration,
) -> Result<Session, SessionError> {
    let spec = spec_for(&id, &new)?;
    let size = PtySize {
        cols: new.size.cols(),
        rows: new.size.rows(),
    };
    // Creating a process (and on Windows a pseudoconsole) is a blocking call.
    let mut pty = tokio::task::spawn_blocking(move || papote_process::pty::spawn(&spec, size))
        .await
        .map_err(std::io::Error::other)??;
    let registration = owned(pty.id());
    let probe = pty.probe();
    let taken = (pty.take_reader(), pty.take_writer());
    let (Some(reader), Some(writer)) = taken else {
        return Err(std::io::Error::other("a new terminal without its output or input").into());
    };
    let shared = Arc::new(Shared::new(State::new(&new, limits)));
    *shared.writer.lock().await = Some(writer);
    let (control, commands) = mpsc::channel(8);
    let (output_done, output_ended) = oneshot::channel();
    let (answers, to_write) = mpsc::channel(16);
    // Dropped when the PTY's owner ends, once every handle is gone: the reader stops then.
    let (closing, closed) = oneshot::channel();
    let reading = read_output(reader, Arc::clone(&shared), answers, output_done, closed);
    tokio::spawn(reading);
    tokio::spawn(write_answers(to_write, Arc::clone(&shared)));
    let owning = own_pty(
        pty,
        registration,
        commands,
        Arc::clone(&shared),
        output_ended,
        closing,
    );
    tokio::spawn(owning);
    Ok(Session::new(
        id,
        new.profile.id.clone(),
        new.owner,
        new.cwd,
        shared,
        control,
        probe,
    ))
}

/// The program, its arguments, folder and the whole session environment.
fn spec_for(id: &TerminalSessionId, new: &NewSession) -> Result<Spec, SessionError> {
    let Some((program, args)) = new.profile.argv.split_first() else {
        return Err(SessionError::EmptyProfile(new.profile.id.to_string()));
    };
    let env = session_env(std::env::vars_os(), id, &new.profile, cfg!(windows));
    let spec = Spec::new(program).args(args).env_clear().cwd(&new.cwd);
    Ok(env
        .into_iter()
        .fold(spec, |spec, (name, value)| spec.env(name, value)))
}

/// Reads the output until its end and applies each chunk; queues the answers owed. Reads
/// nothing while the gate of flow control is shut (`flow.rs`): the program then blocks on its
/// own write.
///
/// Also stops once `closed` resolves (its sender, held by the PTY's owner, is dropped when the
/// session is closed and forgotten). On Unix a background job outside the killed group can
/// keep the terminal open, so its end of output may never come; without this the task would
/// keep the session's state (the emulator, the ring, the log: up to ~190 MiB) and parse that
/// job's output for as long as it runs.
async fn read_output<R: AsyncRead + Unpin>(
    reader: R,
    shared: Arc<Shared>,
    answers: mpsc::Sender<Vec<u8>>,
    done: oneshot::Sender<()>,
    closed: oneshot::Receiver<()>,
) {
    let mut chunks = Chunks::new(reader, CHUNK_BYTES);
    let mut open = shared.pause.subscribe();
    tokio::pin!(closed);
    loop {
        let next = async {
            // The sender lives in `shared`, which this task holds: it cannot be gone.
            open.wait_for(|paused| !*paused).await.ok()?;
            chunks.next().await
        };
        let chunk = tokio::select! {
            _ = &mut closed => break,
            chunk = next => chunk,
        };
        let Some(chunk) = chunk else {
            break;
        };
        let owed = shared.output(chunk);
        // A full queue drops answers rather than stop reading: a program that floods queries
        // without reading its input gets no more of them.
        if !owed.is_empty() {
            let _ = answers.try_send(owed);
        }
    }
    let _ = done.send(());
}

/// Writes the session's answers to the program, in order.
async fn write_answers(mut owed: mpsc::Receiver<Vec<u8>>, shared: Arc<Shared>) {
    while let Some(bytes) = owed.recv().await {
        let mut writer = shared.writer.lock().await;
        if let Some(writer) = writer.as_mut() {
            // A program that has gone needs no answer.
            let _ = writer.write_all(&bytes).await;
            let _ = writer.flush().await;
        }
    }
}

/// Owns the PTY: waits for the program, obeys the handles, and marks the session ended once
/// the program has exited and its output has been read (or [`EXIT_DRAIN`] has passed). Keeps
/// the PTY after that, so a later kill still reaches what is left of the tree, until every
/// handle is gone; dropping the PTY then kills the tree, and dropping `closing` stops the
/// reader. Owns the program's row in the process owners too, `registration`, dropped once
/// the program has exited.
async fn own_pty(
    mut pty: Pty,
    registration: Registration,
    mut commands: mpsc::Receiver<Control>,
    shared: Arc<Shared>,
    output_ended: oneshot::Receiver<()>,
    closing: oneshot::Sender<()>,
) {
    let exit_code = loop {
        tokio::select! {
            status = pty.wait() => break status.ok().and_then(|s| s.code()),
            command = commands.recv() => match command {
                Some(command) => obey(&mut pty, command).await,
                None => {
                    let _ = pty.kill().await;
                    break pty.try_wait().ok().flatten().and_then(|s| s.code());
                }
            },
        }
    };
    // The program has exited or was killed: its pid is no longer the session's.
    drop(registration);
    drain(
        &mut pty,
        &mut commands,
        output_ended,
        shared.pause.subscribe(),
    )
    .await;
    shared.finish(exit_code);
    while let Some(command) = commands.recv().await {
        obey(&mut pty, command).await;
    }
    // Every handle is gone: the session is closed. The tree is killed with the PTY; the
    // reader stops now, whoever still holds the terminal.
    drop(pty);
    drop(closing);
}

/// Waits for the last output once the program has exited: until it is read, or until
/// [`EXIT_DRAIN`] has passed **with the reader free to read**. While flow control holds the
/// reader the clock stops, so a widget that is behind still gets the program's last words; but
/// never past [`DRAIN_MAX`], and the handles' commands are obeyed meanwhile: a kill (a close)
/// ends the wait at once, so a widget that stopped acking cannot keep a close waiting.
async fn drain(
    pty: &mut Pty,
    commands: &mut mpsc::Receiver<Control>,
    output_ended: oneshot::Receiver<()>,
    mut paused: watch::Receiver<bool>,
) {
    let clock = tokio::time::sleep(EXIT_DRAIN);
    let last_resort = tokio::time::sleep(DRAIN_MAX);
    tokio::pin!(output_ended, clock, last_resort);
    let mut reading = !*paused.borrow_and_update();
    loop {
        let now_reading = reading;
        tokio::select! {
            _ = &mut output_ended => return,
            () = &mut clock, if reading => return,
            () = &mut last_resort => return,
            // Waits for the gate to change: shut while reading, open while paused.
            // Only whether it changed is kept: the watch's borrow must not live across an await.
            changed = async { paused.wait_for(move |p| *p == now_reading).await.is_ok() } => {
                if !changed {
                    return;
                }
                reading = !reading;
                if reading {
                    clock.as_mut().reset(tokio::time::Instant::now() + EXIT_DRAIN);
                }
            }
            command = commands.recv() => match command {
                Some(Control::Kill(done)) => {
                    // A tree already gone is what was asked.
                    let _ = pty.kill().await;
                    let _ = done.send(());
                    return;
                }
                Some(command) => obey(pty, command).await,
                None => {
                    let _ = pty.kill().await;
                    return;
                }
            },
        }
    }
}

async fn obey(pty: &mut Pty, command: Control) {
    match command {
        Control::Resize(size, allowed, tell) => {
            let resized = allowed().and_then(|()| Ok(pty.resize(size)?));
            let _ = tell.send(resized);
        }
        Control::HangUp => {
            // A failed hang-up is followed by the kill after the grace period.
            let _ = pty.hangup();
        }
        Control::Kill(done) => {
            // A tree already gone is what was asked.
            let _ = pty.kill().await;
            let _ = done.send(());
        }
    }
}

#[cfg(test)]
#[path = "run_tests.rs"]
mod tests;
