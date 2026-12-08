//! The server stops: every plugin process is stopped and waited for, and none starts again.
//!
//! A process is stopped as an idle stop or a removal stops it ([`Client::stop`]): on Unix its
//! group is sent `SIGTERM` and given its grace before it is killed (a runner ends the programs
//! it started in that time); on Windows its Job object kills the tree at once. A start under way
//! when the stop begins is killed when it ends, as one of a plugin removed meanwhile is.

use crate::client::Client;
use crate::host::{Inner, Slot, lock};
use papote_core::plugin::PluginError;
use std::sync::Arc;
use std::sync::atomic::Ordering;
use tokio::task::JoinSet;

/// Why a plugin does not start once the server is stopping.
const STOPPING: &str = "Papote is stopping";

impl Inner {
    /// Stops every plugin process of every workspace at once and returns when they are all
    /// gone. Their proxy credentials are withdrawn. From the first call on, no process starts.
    pub(crate) async fn shutdown(&self) {
        self.closing.store(true, Ordering::SeqCst);
        let slots: Vec<Arc<Slot>> = lock(&self.slots).values().cloned().collect();
        let mut stops = JoinSet::new();
        // The plugin processes alone: the terminals' and runs' tasks below are not counted.
        let mut processes = 0usize;
        for slot in &slots {
            let client: Option<Arc<Client>> = {
                let mut st = lock(&slot.state);
                // A start under way ends on a generation no longer current: it kills its process.
                st.generation += 1;
                st.client.take()
            };
            if let Some(client) = client {
                processes += 1;
                stops.spawn(async move { client.stop().await });
            }
            // It and its programs lose the proxy with it.
            self.withdraw_credential(slot);
        }
        // The terminals are the core's, not the plugins': ended with the server.
        if let Some(terminals) = self
            .sandbox
            .as_ref()
            .and_then(|s| s.terminal.terminals.clone())
        {
            stops.spawn(async move { terminals.end_all().await });
        }
        // So are the runs.
        if let Some(runs) = self.sandbox.as_ref().and_then(|s| s.run.tables.clone()) {
            stops.spawn(async move { runs.end_all().await });
        }
        while stops.join_next().await.is_some() {}
        if processes > 0 {
            eprintln!("papote-server: {processes} plugin process(es) stopped");
        }
    }
}

/// [`PluginError::Unavailable`] once the server is stopping, for a start to refuse itself.
pub(crate) fn refuse_when_closing(host: &Inner) -> Result<(), PluginError> {
    if host.closing.load(Ordering::SeqCst) {
        return Err(PluginError::Unavailable(STOPPING.into()));
    }
    Ok(())
}
