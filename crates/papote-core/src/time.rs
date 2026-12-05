//! Time as the core sees it: milliseconds since the Unix epoch, read through [`Clock`].

use serde::{Deserialize, Serialize};
use ts_rs::TS;

/// Milliseconds since the Unix epoch (UTC). A `number` in TypeScript: it stays below 2^53.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct Timestamp(#[ts(type = "number")] pub i64);

/// The current time. The core never reads the OS clock itself, so tests can fix it.
pub trait Clock: Send + Sync {
    /// Now.
    fn now(&self) -> Timestamp;
}
