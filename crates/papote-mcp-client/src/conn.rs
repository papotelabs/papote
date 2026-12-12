//! What one link's connection holds whatever its era: the transport, the limits, the calls'
//! turnstile, request ids, the protocol last found and the news not yet handed to the registry
//! ([`McpClient::take_news`]).
//!
//! [`McpClient::take_news`]: papote_core::link::McpClient::take_news

use crate::fault::Fault;
use crate::limits::Limits;
use crate::transport::Transport;
use papote_core::link::ServerNews;
use papote_core::link::record::LinkProtocol;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, MutexGuard};
use tokio::sync::Semaphore;

/// One link's connection.
pub(crate) struct Conn {
    /// The way to the server.
    pub(crate) transport: Transport,
    /// The sizes and times.
    pub(crate) limits: Limits,
    /// At most [`Limits::calls_per_link`] `tools/call`s at a time.
    pub(crate) calls: Semaphore,
    next_id: AtomicU64,
    found: Mutex<Option<LinkProtocol>>,
    news: Mutex<ServerNews>,
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    // A panic while holding it leaves plain data, still usable.
    m.lock().unwrap_or_else(|p| p.into_inner())
}

impl Conn {
    /// A connection over `transport`.
    pub(crate) fn new(transport: Transport, limits: Limits) -> Self {
        Self {
            transport,
            calls: Semaphore::new(limits.calls_per_link.max(1)),
            limits,
            next_id: AtomicU64::new(1),
            found: Mutex::new(None),
            news: Mutex::new(ServerNews::default()),
        }
    }

    /// A request id not used before on this connection.
    pub(crate) fn next_id(&self) -> u64 {
        self.next_id.fetch_add(1, Ordering::Relaxed)
    }

    /// The protocol this client found last, newer than what the link remembers.
    pub(crate) fn found(&self) -> Option<LinkProtocol> {
        lock(&self.found).clone()
    }

    /// Records the protocol a probe or a new session agreed. When it differs from the
    /// `remembered` one and `tell` is set, it becomes news for the registry to save; a probe
    /// the registry asked for answers it directly and does not tell.
    pub(crate) fn set_found(
        &self,
        protocol: LinkProtocol,
        remembered: Option<&LinkProtocol>,
        tell: bool,
    ) {
        if tell && remembered != Some(&protocol) {
            lock(&self.news).protocol = Some(protocol.clone());
        }
        *lock(&self.found) = Some(protocol);
    }

    /// The server said its tool list changed.
    pub(crate) fn list_changed(&self) {
        lock(&self.news).list_changed = true;
    }

    /// The news since last asked, forgotten once handed over.
    pub(crate) fn take_news(&self) -> ServerNews {
        std::mem::take(&mut *lock(&self.news))
    }
}

/// `work` within `limit`, a timeout becoming [`Fault::Timeout`].
pub(crate) async fn within<T>(
    limit: std::time::Duration,
    work: impl Future<Output = Result<T, Fault>>,
) -> Result<T, Fault> {
    tokio::time::timeout(limit, work)
        .await
        .unwrap_or(Err(Fault::Timeout(limit)))
}
