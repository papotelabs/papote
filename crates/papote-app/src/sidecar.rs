//! Starting the real `papote-server`, through `papote-process`.
//!
//! The sidecar sits beside the app's executable (the cargo target folder's `debug` in
//! development, the install folder once bundled). There are no versioned copies of it: an
//! update replaces the install folder's files once the app and its sidecar have stopped (wiki:
//! Updates and distribution › Papote updates).
//!
//! Its stdout carries the start-up lines ([`crate::boot_read`]); its stderr, the server's log,
//! goes line by line to `papote.log` ([`LogFile`]) and to the app's own stderr (the terminal
//! under `tauri dev`).

use crate::boot_read::{StartUp, read_start_up};
use crate::boot_status::{BootFailure, Tracker};
use crate::log_file::{LogFile, now_ms};
use crate::options::sidecar_args;
use crate::supervisor::{Running, Starter};
use crate::token::LaunchToken;
use async_trait::async_trait;
use papote_core::boot::FailureKind;
use papote_core::provider_pick::Picked;
use papote_process::{ChildStderr, ChildStdin, Io, Spec, Supervised, spawn};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::Duration;
use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};

/// How long a start may take, from starting the process to its ready line. Long enough for a
/// slow step to show as "taking longer than usual" (15 s, the shell's timer) for a while.
pub const READY_TIMEOUT: Duration = Duration::from_secs(90);

/// The longest stderr line read at once; a longer one is logged in pieces.
const MAX_STDERR_LINE: u64 = 8192;

/// The sidecar's path: `papote-server` beside `app_exe`.
pub fn server_beside(app_exe: &Path) -> Option<PathBuf> {
    let name = format!("papote-server{}", std::env::consts::EXE_SUFFIX);
    Some(app_exe.parent()?.join(name))
}

/// Starts `program`; the environment (`ANTHROPIC_API_KEY` among it) is inherited, and the
/// sidecar detects and chooses the providers itself.
pub struct SidecarStarter {
    /// The `papote-server` executable.
    pub program: PathBuf,
    /// The data folder it is given.
    pub data_dir: PathBuf,
    /// The dev server's origin, in a debug build loading it.
    pub dev_origin: Option<String>,
    /// The provider `PAPOTE_PROVIDER` forces, passed on as `--provider`.
    pub forced: Option<Picked>,
    /// Papote runs in its dev loop ([`crate::dev_loop`]), passed on as `--dev-loop`.
    pub dev_loop: bool,
    /// Where its stderr is kept, when the log file could be opened.
    pub log: Option<LogFile>,
}

#[async_trait]
impl Starter for SidecarStarter {
    async fn start(
        &self,
        token: &LaunchToken,
        tracker: &Tracker,
    ) -> Result<(u16, Box<dyn Running>), BootFailure> {
        if !self.program.is_file() {
            return Err(BootFailure::new(
                FailureKind::MissingServer,
                format!(
                    "its server program is missing ({}); reinstalling Papote should fix this.",
                    self.program.display()
                ),
            ));
        }
        let spec = Spec::new(&self.program)
            .args(sidecar_args(
                &self.data_dir,
                self.forced,
                self.dev_origin.as_deref(),
                self.dev_loop,
            ))
            .stdin(Io::Piped)
            .stdout(Io::Piped)
            // The server logs to stderr, never with the token.
            .stderr(Io::Piped);
        let could_not = |why: String| {
            BootFailure::new(
                FailureKind::CouldNotStart,
                format!("the system could not start its server ({why})."),
            )
        };
        let mut child = spawn(&spec).map_err(|e| could_not(e.to_string()))?;
        let (Some(mut stdin), Some(stdout), Some(stderr)) =
            (child.take_stdin(), child.take_stdout(), child.take_stderr())
        else {
            let _ = child.kill().await;
            return Err(could_not("a pipe to it is missing".into()));
        };
        tokio::spawn(keep_stderr(stderr, self.log.clone()));

        let handshake = async {
            let line = format!("{}\n", token.expose());
            let sent = async {
                stdin.write_all(line.as_bytes()).await?;
                stdin.flush().await
            };
            if sent.await.is_err() {
                return Ok((StartUp::Ended, None));
            }
            let mut reader = BufReader::new(stdout);
            let ended = read_start_up(&mut reader, tracker).await?;
            Ok::<_, BootFailure>((ended, Some(reader)))
        };
        let (ended, reader) = match tokio::time::timeout(READY_TIMEOUT, handshake).await {
            Ok(Ok(read)) => read,
            Ok(Err(failure)) => {
                let _ = child.kill().await;
                return Err(failure);
            }
            Err(_) => {
                let _ = child.kill().await;
                return Err(BootFailure::new(
                    FailureKind::TimedOut,
                    format!(
                        "its server did not finish starting within {} seconds.",
                        READY_TIMEOUT.as_secs()
                    ),
                ));
            }
        };
        let port = match ended {
            StartUp::Ready(port) => port,
            StartUp::Failed(failure) => {
                reap(&mut child).await;
                return Err(failure);
            }
            StartUp::Ended => {
                let how = exit_of(&mut child).await;
                return Err(BootFailure::new(
                    FailureKind::Crashed,
                    format!("its server stopped while starting{how}."),
                ));
            }
        };
        // Nothing more is expected on stdout; drain it so a stray print never blocks the server.
        if let Some(mut rest) = reader {
            tokio::spawn(async move {
                let _ = tokio::io::copy(&mut rest, &mut tokio::io::sink()).await;
            });
        }
        Ok((
            port,
            Box::new(Sidecar {
                child,
                stdin: Some(stdin),
            }),
        ))
    }
}

/// Copies the server's stderr, line by line, to the log file and this process's stderr,
/// until it closes.
async fn keep_stderr(stderr: ChildStderr, log: Option<LogFile>) {
    copy_lines(stderr, log).await;
}

/// [`keep_stderr`] over any reader. A read error is logged and ends the copy; it never panics
/// (`eprintln!` does when this process's own stderr is closed, so the write ignores its
/// failure).
async fn copy_lines<R: tokio::io::AsyncRead + Unpin>(source: R, log: Option<LogFile>) {
    let mut reader = BufReader::new(source);
    let mut buf = Vec::new();
    loop {
        buf.clear();
        match (&mut reader)
            .take(MAX_STDERR_LINE)
            .read_until(b'\n', &mut buf)
            .await
        {
            Ok(0) => return,
            Err(e) => {
                let text = format!("the server's stderr could not be read, no longer copied: {e}");
                let _ = writeln!(std::io::stderr(), "papote-app: {text}");
                if let Some(log) = &log {
                    log.write(now_ms(), "app", &text);
                }
                return;
            }
            Ok(_) => {}
        }
        let text = String::from_utf8_lossy(&buf);
        let text = text.trim_end();
        let _ = writeln!(std::io::stderr(), "{text}");
        if let Some(log) = &log {
            log.write(now_ms(), "stderr", text);
        }
    }
}

/// ` (exit code: 1)` once the child has exited (or does within a moment), else kills it and
/// says nothing.
async fn exit_of(child: &mut Supervised) -> String {
    match tokio::time::timeout(Duration::from_secs(2), child.wait()).await {
        Ok(Ok(status)) => format!(" ({status})"),
        _ => {
            let _ = child.kill().await;
            String::new()
        }
    }
}

/// Waits a moment for a child that said it is exiting, then kills it.
async fn reap(child: &mut Supervised) {
    let _ = exit_of(child).await;
}

/// A running sidecar. Its stdin stays open while it runs: closing it is the stop signal.
struct Sidecar {
    child: Supervised,
    stdin: Option<ChildStdin>,
}

#[async_trait]
impl Running for Sidecar {
    async fn exited(&mut self) -> String {
        match self.child.wait().await {
            Ok(status) => format!("its server stopped ({status})."),
            Err(e) => format!("its server could not be watched ({e})."),
        }
    }

    async fn stop(mut self: Box<Self>, grace: Duration) {
        drop(self.stdin.take());
        if tokio::time::timeout(grace, self.child.wait())
            .await
            .is_err()
        {
            let _ = self.child.kill().await;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_server_sits_beside_the_app() {
        let app = Path::new("dir").join(format!("papote-app{}", std::env::consts::EXE_SUFFIX));
        let server = server_beside(&app).unwrap();
        assert_eq!(server.parent(), Some(Path::new("dir")));
        assert!(
            server
                .file_name()
                .unwrap()
                .to_string_lossy()
                .starts_with("papote-server")
        );
    }

    /// Yields `lines`, then fails as a broken pipe would.
    struct Breaks(Option<&'static [u8]>);

    impl tokio::io::AsyncRead for Breaks {
        fn poll_read(
            mut self: std::pin::Pin<&mut Self>,
            _: &mut std::task::Context<'_>,
            buf: &mut tokio::io::ReadBuf<'_>,
        ) -> std::task::Poll<std::io::Result<()>> {
            std::task::Poll::Ready(match self.0.take() {
                Some(bytes) => {
                    buf.put_slice(bytes);
                    Ok(())
                }
                None => Err(std::io::Error::other("pipe broke")),
            })
        }
    }

    #[tokio::test]
    async fn a_stderr_read_error_is_logged_and_ends_the_copy() {
        let dir = tempfile::tempdir().unwrap();
        let log = LogFile::open(&dir.path().join("papote.log")).unwrap();
        copy_lines(Breaks(Some(b"first line\n")), Some(log.clone())).await;
        assert!(log.flush(Duration::from_secs(5)));
        let text = std::fs::read_to_string(log.path()).unwrap();
        assert!(text.contains("first line"));
        assert!(text.contains("could not be read") && text.contains("pipe broke"));
    }

    #[tokio::test]
    async fn a_missing_server_is_a_permanent_failure() {
        let starter = SidecarStarter {
            program: PathBuf::from("no/such/papote-server.exe"),
            data_dir: PathBuf::from("data"),
            dev_origin: None,
            forced: Some(Picked::Demo),
            dev_loop: false,
            log: None,
        };
        let tracker = Tracker::new(Box::new(|_| {}), Box::new(|_| {}), || 0, None);
        let token = LaunchToken::generate().unwrap();
        let Err(failure) = starter.start(&token, &tracker).await else {
            panic!("started a missing program");
        };
        assert_eq!(failure.kind, FailureKind::MissingServer);
        assert!(failure.kind.permanent());
        assert!(failure.reason.contains("papote-server.exe"));
    }
}
