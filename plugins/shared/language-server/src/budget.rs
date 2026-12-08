//! How long a start may take. The host cuts an editor handler at 15 s and a tool call at 120 s,
//! and a cut restarts the component, which kills the half-started server: so the next hover
//! would start it over, and time out again. A start runs inside [`within`] the call's budget,
//! and each of its steps (a probe, `initialize`) takes at most what is left ([`step`]): a slow
//! first start then fails with a sentence, and the component and its server stay.
//!
//! The component is single-threaded, so the budget of the call under way is a thread-local.

use std::cell::Cell;
use std::time::{Duration, Instant};

/// A start made for an editor handler: the host gives the handler 15 s.
pub const HANDLER: Duration = Duration::from_secs(12);
/// A start made for a tool call: the host gives the call 120 s, and the question after the start
/// may wait up to 60 s (`requestTimeout`).
pub const TOOL: Duration = Duration::from_secs(50);
/// The least a step is given, even past the budget, so it can say why it failed.
const LEAST: Duration = Duration::from_secs(1);

thread_local! {
    static DEADLINE: Cell<Option<Instant>> = const { Cell::new(None) };
}

/// Runs `work` with `budget` for any start it makes.
pub fn within<T>(budget: Duration, work: impl FnOnce() -> T) -> T {
    let before = DEADLINE.with(|deadline| deadline.replace(Some(Instant::now() + budget)));
    let answer = work();
    DEADLINE.with(|deadline| deadline.set(before));
    answer
}

/// The time a step of a start may take: `cap`, or what is left of the call's budget when that is
/// less (at least a second).
pub fn step(cap: Duration) -> Duration {
    let left = DEADLINE.with(Cell::get).map_or(cap, |deadline| deadline.saturating_duration_since(Instant::now()));
    cap.min(left).max(LEAST)
}

/// [`step`] in milliseconds, for a program's timeout.
pub fn step_ms(cap: Duration) -> u32 {
    u32::try_from(step(cap).as_millis()).unwrap_or(u32::MAX)
}
