//! The memory cap of one component (wiki: Plugin sandbox › Limits: 256 MiB per component).
//!
//! A component holds several core instances, each with its own linear memory (a JavaScript
//! engine's, the WASI adapter's). wasmtime asks the limiter about each memory on its own, so
//! the cap is kept on the **sum**: memories never shrink, so adding `desired - current` at each
//! growth keeps the sum exact.

use wasmtime::ResourceLimiter;

/// Most table entries a component may hold: tables hold function references, and a million is
/// far beyond any plugin's need.
const MAX_TABLE_ELEMENTS: usize = 1_000_000;

/// Most tables a component may hold, all its instances together: a handful per core module
/// is usual, so this is far beyond any plugin's need.
const MAX_TABLES: usize = 1_000;

/// Refuses a memory growth that would take the component's memories, together, over `cap`.
/// A refused growth is a failed `memory.grow` for the guest (it sees an out-of-memory), not a
/// trap: the engine may recover, and the runner does not have to restart it.
#[derive(Debug)]
pub struct MemoryCap {
    cap: usize,
    total: usize,
}

impl MemoryCap {
    /// A limiter allowing `cap` bytes of linear memory in all.
    pub fn new(cap: usize) -> Self {
        Self { cap, total: 0 }
    }
}

impl ResourceLimiter for MemoryCap {
    fn memory_growing(
        &mut self,
        current: usize,
        desired: usize,
        _maximum: Option<usize>,
    ) -> anyhow::Result<bool> {
        let after = self.total.saturating_add(desired.saturating_sub(current));
        if after > self.cap {
            eprintln!(
                "runner: refused a memory growth to {after} bytes (cap {})",
                self.cap
            );
            return Ok(false);
        }
        self.total = after;
        Ok(true)
    }

    /// Most tables the store may hold, over every instance of the component.
    fn tables(&self) -> usize {
        MAX_TABLES
    }

    fn table_growing(
        &mut self,
        _current: usize,
        desired: usize,
        _maximum: Option<usize>,
    ) -> anyhow::Result<bool> {
        Ok(desired <= MAX_TABLE_ELEMENTS)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sums_memories_and_refuses_over_the_cap() -> anyhow::Result<()> {
        let mut cap = MemoryCap::new(100);
        assert!(cap.memory_growing(0, 60, None)?);
        assert!(cap.memory_growing(0, 30, None)?);
        assert_eq!(cap.total, 90);
        // The first memory grows by 20: 110 is over the cap.
        assert!(!cap.memory_growing(60, 80, None)?);
        assert!(cap.memory_growing(60, 70, None)?);
        assert_eq!(cap.total, 100);
        assert!(!cap.table_growing(0, MAX_TABLE_ELEMENTS + 1, None)?);
        assert_eq!(cap.tables(), MAX_TABLES, "the number of tables is capped");
        Ok(())
    }
}
