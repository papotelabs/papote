//! Running a program to completion with a timeout and a cap on what it prints.

use crate::{Io, ProcessError, Spec, spawn};
use std::process::ExitStatus;
use std::time::Duration;
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};
use tokio::task::JoinHandle;

/// How long the output may still take to end once the child has exited (or been killed at the
/// timeout) and the rest of its tree with it. A process that left the tree (on Unix, one that
/// started a session of its own with `setsid`) can hold the pipes open for ever; after this the
/// run stops reading and returns what it has, marked [`Finished::cut`].
pub const OUTPUT_GRACE: Duration = Duration::from_secs(1);

/// Bytes read from a pipe at a time.
const READ_CHUNK: usize = 8192;

/// Bounds for [`run`]. Both are required: an unbounded run leaks its children.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Limits {
    /// After this the tree is killed and [`Finished::status`] is `None`. The run returns at
    /// most [`OUTPUT_GRACE`] later.
    pub timeout: Duration,
    /// Bytes kept of stdout, and separately of stderr; the rest is read and dropped so the
    /// child never blocks on a full pipe.
    pub max_output: usize,
}

/// What a run produced.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Finished {
    /// The exit status; `None` when the timeout killed it. A pass is judged on this only,
    /// never on the output.
    pub status: Option<ExitStatus>,
    /// Up to `max_output` bytes of standard output.
    pub stdout: Vec<u8>,
    /// Up to `max_output` bytes of standard error.
    pub stderr: Vec<u8>,
    /// How many bytes of stdout and of stderr were dropped by the cap, so a caller can say so.
    pub dropped: (u64, u64),
    /// The output did not end within [`OUTPUT_GRACE`] of the child's end: a process outside
    /// its tree still held the pipes, and whatever it wrote after is not here (nor counted in
    /// `dropped`).
    pub cut: bool,
}

impl Finished {
    /// Whether it timed out.
    pub fn timed_out(&self) -> bool {
        self.status.is_none()
    }
}

/// Starts `spec` with stdin null and stdout/stderr piped (whatever the spec said), waits at
/// most `limits.timeout`, and returns the capped output.
pub async fn run(spec: &Spec, limits: Limits) -> Result<Finished, ProcessError> {
    run_with_input(spec, None, limits).await
}

/// As [`run`], writing `input` to the child's stdin and then closing it (stdin is null when
/// `input` is `None`). The input is written while the output is read, so a child that answers
/// before it has read everything cannot block the run; a child that exits without reading it
/// all is not an error. The writing ends with the run: a process outside the tree that holds
/// stdin and never reads it cannot keep the input in memory after.
pub async fn run_with_input(
    spec: &Spec,
    input: Option<Vec<u8>>,
    limits: Limits,
) -> Result<Finished, ProcessError> {
    let spec = spec
        .clone()
        .stdin(if input.is_some() { Io::Piped } else { Io::Null })
        .stdout(Io::Piped)
        .stderr(Io::Piped);
    let mut child = spawn(&spec)?;
    let _writing = input
        .zip(child.take_stdin())
        .map(|(input, stdin)| write_input(stdin, input));
    let out = child.take_stdout();
    let err = child.take_stderr();
    let cap = limits.max_output;
    let (mut stdout, mut stderr) = (Captured::default(), Captured::default());
    // Once the child exits or the timeout passes, the rest of the tree is killed too, which
    // closes every copy of the pipes the tree held, so reading ends. A process that left the
    // tree may still hold them: the reading then gets `OUTPUT_GRACE` more, no longer.
    let waiting = async {
        let waited = tokio::time::timeout(limits.timeout, child.wait()).await;
        match waited {
            Ok(status) => {
                let status = status?;
                // Already gone or not: the remaining tree goes either way.
                let _ = child.kill().await;
                Ok::<_, ProcessError>(Some(status))
            }
            Err(_elapsed) => {
                child.kill().await?;
                Ok(None)
            }
        }
    };
    let (status, cut) = {
        let reading = async {
            tokio::try_join!(
                read_capped(out, cap, &mut stdout),
                read_capped(err, cap, &mut stderr)
            )
        };
        // Dropped at the end of this block, which closes our ends of the pipes.
        let (status, read) = read_while(waiting, reading).await;
        (status?, read?)
    };
    Ok(Finished {
        status,
        stdout: stdout.kept,
        stderr: stderr.kept,
        dropped: (stdout.dropped, stderr.dropped),
        cut,
    })
}

/// The writing of a run's input, aborted when dropped.
struct Writing(JoinHandle<()>);

impl Drop for Writing {
    fn drop(&mut self) {
        self.0.abort();
    }
}

/// Writes `input` to `stdin` in a task of its own, then closes it (by dropping it); the task
/// ends when the [`Writing`] is dropped, whether or not it is done.
fn write_input(mut stdin: impl AsyncWrite + Unpin + Send + 'static, input: Vec<u8>) -> Writing {
    Writing(tokio::spawn(async move {
        // A child that stops reading closes the pipe: what is left is dropped.
        let _ = stdin.write_all(&input).await;
    }))
}

/// Drives `reading` while `waiting` runs, then gives it at most [`OUTPUT_GRACE`]. Gives what
/// `waiting` gave and whether the reading was cut short.
async fn read_while<W, S>(
    waiting: impl Future<Output = W>,
    reading: impl Future<Output = Result<S, ProcessError>>,
) -> (W, Result<bool, ProcessError>) {
    tokio::pin!(waiting, reading);
    let mut read = None;
    let status = loop {
        tokio::select! {
            done = &mut reading, if read.is_none() => read = Some(done),
            status = &mut waiting => break status,
        }
    };
    let read = match read {
        Some(done) => done.map(|_| false),
        None => match tokio::time::timeout(OUTPUT_GRACE, &mut reading).await {
            Ok(done) => done.map(|_| false),
            Err(_elapsed) => Ok(true),
        },
    };
    (status, read)
}

/// What was read of one stream: kept up to the cap, the rest counted. Outside the reading, so
/// a reading cut short still gives what it got.
#[derive(Default)]
struct Captured {
    kept: Vec<u8>,
    dropped: u64,
}

async fn read_capped<R: AsyncRead + Unpin>(
    pipe: Option<R>,
    cap: usize,
    into: &mut Captured,
) -> Result<(), ProcessError> {
    let Some(mut pipe) = pipe else {
        return Ok(());
    };
    // On the heap: held across the await, an array would sit inline in every future that runs
    // a program, and an unoptimised build copies those futures in each poll frame up the chain;
    // the start's detection, polled on the main thread, then overflowed its stack.
    let mut buf = vec![0u8; READ_CHUNK];
    loop {
        let n = pipe.read(&mut buf).await?;
        if n == 0 {
            return Ok(());
        }
        let room = cap.saturating_sub(into.kept.len()).min(n);
        into.kept.extend_from_slice(&buf[..room]);
        into.dropped += (n - room) as u64;
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)] // a failing unwrap is a failing test
    use super::*;

    #[tokio::test]
    async fn the_writing_of_the_input_ends_with_the_run() {
        // A reader that never reads, as a process outside the tree holding stdin.
        let (ours, mut theirs) = tokio::io::duplex(64);
        let writing = write_input(ours, vec![0; 1024 * 1024]);
        tokio::task::yield_now().await;
        assert!(theirs.write_all(b"x").await.is_ok(), "still writing");
        drop(writing);
        // Writes go through until the task is aborted and its end dropped; then one fails (a
        // write blocked on a full pipe is woken by the drop).
        let gone = tokio::time::timeout(Duration::from_secs(30), async {
            while theirs.write_all(b"x").await.is_ok() {
                tokio::task::yield_now().await;
            }
        })
        .await;
        assert!(gone.is_ok(), "the writer and its input are gone");
    }

    /// A run's future holds no read buffer: every future that runs a program inlines it, and
    /// the start's detection (`claude`, `codex`) overflowed the main thread's stack in a debug
    /// build when two 8 KiB arrays did.
    #[test]
    fn a_runs_future_stays_small() {
        let spec = Spec::new("program");
        let limits = Limits {
            timeout: Duration::from_secs(1),
            max_output: 1,
        };
        let size = std::mem::size_of_val(&run(&spec, limits));
        assert!(size < READ_CHUNK, "run's future is {size} bytes");
    }
}
