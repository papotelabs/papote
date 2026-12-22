//! A segment's memory cap (`claudeMaxMemoryMb`, wiki: Claude Code provider › Limits): the
//! watch the CLI providers share ([`papote_provider_cli_common::memory`]), woken as
//! [`Item::OverMemory`] on the segment's channel, its failures worded for Claude Code.

use crate::segment::Item;
use papote_core::provider::ProviderError;
use papote_provider_cli_common::memory as shared;

// What the tests of the watch read it with.
#[cfg(test)]
pub(crate) use shared::Readings;
#[cfg(test)]
use {papote_process::ProcessError, std::sync::Arc, std::time::Duration, tokio::sync::mpsc};

/// The cap of one segment and what was read of its tree.
pub(crate) type Watch = shared::Watch<Item>;

/// The watch of a segment capped at `cap` bytes, reading nothing yet.
pub(crate) fn new_watch(cap: u64) -> Watch {
    Watch::new("Claude Code", cap, Item::OverMemory)
}

/// The failure of a process whose tree passed `cap` bytes: `Other`, its text naming the cap
/// and ending with what failed (`the turn failed`, `the compaction failed`).
pub(crate) fn over_cap_ending(cap: u64, ending: &str) -> ProviderError {
    shared::over_cap_ending("Claude Code", cap, ending)
}

/// [`shared::watch`], waking the segment with [`Item::OverMemory`].
#[cfg(test)]
pub(crate) async fn watch<F>(
    read: F,
    cap: u64,
    every: Duration,
    readings: Arc<Readings>,
    tx: mpsc::Sender<Item>,
) where
    F: Fn() -> Result<u64, ProcessError> + Send + Sync + 'static,
{
    shared::watch(read, cap, every, readings, tx, Item::OverMemory).await;
}
