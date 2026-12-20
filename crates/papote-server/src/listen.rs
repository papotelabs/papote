//! The listener: bound to `127.0.0.1` only, each connection accepted checked and served in a
//! task of its own ([`crate::connection`]).

use crate::accept_pause::AcceptPause;
use crate::auth::{Gate, Token};
use crate::connection;
use crate::methods::App;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use tokio::net::TcpListener;
use tokio::task::JoinHandle;

/// Listens on `127.0.0.1:<port>` (0: the OS picks). Never on another interface.
pub async fn bind(port: u16) -> std::io::Result<TcpListener> {
    TcpListener::bind(("127.0.0.1", port)).await
}

/// Accepts connections until the task is aborted. Each is checked against `token` and
/// `origins` before it opens.
pub fn serve(
    listener: TcpListener,
    app: Arc<App>,
    token: Token,
    origins: Vec<String>,
) -> std::io::Result<JoinHandle<()>> {
    let port = listener.local_addr()?.port();
    let gate = Arc::new(Gate {
        port,
        token,
        origins,
    });
    let next = AtomicU64::new(1);
    let unauthenticated = Arc::new(tokio::sync::Semaphore::new(connection::MAX_UNAUTHENTICATED));
    Ok(tokio::spawn(async move {
        let mut pause = AcceptPause::default();
        loop {
            match listener.accept().await {
                Ok((stream, _)) => {
                    pause.reset();
                    // Too many connections still before their handshake: drop this one (its
                    // socket closes here) rather than let idle ones use up the descriptors.
                    let Ok(seat) = unauthenticated.clone().try_acquire_owned() else {
                        eprintln!(
                            "papote-server: too many unauthenticated connections, one dropped"
                        );
                        continue;
                    };
                    let conn = next.fetch_add(1, Ordering::Relaxed);
                    let serving = connection::serve(app.clone(), gate.clone(), stream, conn, seat);
                    tokio::spawn(serving);
                }
                Err(e) => {
                    // A lasting error (out of file handles) fails every accept at once: wait
                    // before the next, rather than spin and flood the log.
                    let wait = pause.next();
                    eprintln!("papote-server: accept failed: {e}; retrying in {wait:?}");
                    tokio::time::sleep(wait).await;
                }
            }
        }
    }))
}
