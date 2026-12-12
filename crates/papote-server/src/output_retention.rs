//! Retention of saved command outputs on a timer, as the Activity log's
//! ([`crate::activity_writer::PRUNE_EVERY`]): every workspace is pruned by its own settings at
//! start and then every hour, so age applies to a workspace that has gone quiet. The other
//! moments (after a run saved an output, after the setting changed) are the engine's.

use papote_core::engine::Engine;
use std::sync::Arc;
use tokio::task::JoinHandle;

/// Prunes every workspace's saved outputs now and every [`crate::activity_writer::PRUNE_EVERY`].
/// A failure is logged; the timer goes on.
pub fn spawn_output_retention(engine: Arc<Engine>) -> JoinHandle<()> {
    tokio::spawn(async move {
        let mut every = tokio::time::interval(crate::activity_writer::PRUNE_EVERY);
        every.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
        loop {
            every.tick().await;
            match engine.prune_all_outputs().await {
                Ok(0) => {}
                Ok(n) => eprintln!("papote-server: command outputs: {n} removed by retention"),
                Err(e) => eprintln!("papote-server: command outputs: pruning failed: {e}"),
            }
        }
    })
}
