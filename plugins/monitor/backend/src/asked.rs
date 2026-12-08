//! Which processes the sampler still asks the system for their executable and command line.
//!
//! sysinfo's `UpdateKind::OnlyIfNotSet` takes a value that could not be read (a protected or
//! elevated process) as "not set", so asking every sample opens those processes again and again:
//! in all mode, hundreds of failed opens every 1 to 2 s. So each process (PID and start time) is
//! asked at most [`TRIES`] times, until both came back; a reused PID is a new process. A few tries
//! rather than one, because a process read just as it starts may not have its command line yet.

use crate::history::Key;
use std::collections::{HashMap, HashSet};

/// How many samples ask a process for what it has not given yet.
pub const TRIES: u8 = 3;

/// The processes asked, and how many times each was asked without an answer.
#[derive(Debug, Default)]
pub struct Asked {
    tries: HashMap<Key, u8>,
}

impl Asked {
    /// Whether `key` is still to be asked.
    pub fn to_ask(&self, key: Key) -> bool {
        self.tries.get(&key).is_none_or(|n| *n < TRIES)
    }

    /// The answer of an ask: `got`, both values read, ends the asking; otherwise one try is spent.
    pub fn answered(&mut self, key: Key, got: bool) {
        let n = self.tries.entry(key).or_default();
        *n = if got { TRIES } else { n.saturating_add(1) };
    }

    /// Forgets the processes not in `alive`, so the map holds no more than the process table.
    pub fn keep_only(&mut self, alive: &HashSet<Key>) {
        self.tries.retain(|k, _| alive.contains(k));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_process_that_never_answers_is_asked_three_times_then_left_alone() {
        let mut asked = Asked::default();
        let key = (4, 100);
        for _ in 0..TRIES {
            assert!(asked.to_ask(key));
            asked.answered(key, false);
        }
        assert!(!asked.to_ask(key));
    }

    #[test]
    fn a_process_that_answered_is_not_asked_again() {
        let mut asked = Asked::default();
        asked.answered((4, 100), true);
        assert!(!asked.to_ask((4, 100)));
    }

    #[test]
    fn a_reused_pid_is_a_new_process() {
        let mut asked = Asked::default();
        asked.answered((4, 100), true);
        assert!(asked.to_ask((4, 200)));
    }

    #[test]
    fn ended_processes_are_forgotten() {
        let mut asked = Asked::default();
        asked.answered((4, 100), true);
        asked.answered((5, 100), true);
        asked.keep_only(&HashSet::from([(5, 100)]));
        assert!(asked.to_ask((4, 100)));
        assert!(!asked.to_ask((5, 100)));
    }
}
