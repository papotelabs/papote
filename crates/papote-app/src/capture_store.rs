//! The screen captures the app holds until the shell takes them (wiki: Screenshot plugin, "4.
//! Host capabilities in the app").
//!
//! The pixels go to the webview only, and only by a handle: `capture_screen` and the global key
//! put a picture here and give out its handle; `take_capture` hands it over once. Invariants:
//! a picture is taken at most once, is gone [`EXPIRY`] after it was put, and at most [`MAX_HELD`]
//! are held (a new one pushes out the oldest), so a shell that never takes them cannot pile up
//! screens in memory.

use crate::screen_capture::Shot;
use serde::{Deserialize, Serialize};
use std::collections::VecDeque;
use std::sync::Mutex;
use std::time::{Duration, Instant};
use ts_rs::TS;

/// How long a capture waits to be taken.
pub(crate) const EXPIRY: Duration = Duration::from_secs(30);

/// How many captures are held at once.
pub(crate) const MAX_HELD: usize = 2;

/// An opaque name for one held capture, `cap_` and 32 hex digits from the system's random
/// source, so a page cannot guess another's. Not a domain id: it lives in the app's memory only.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct CaptureHandle(String);

impl CaptureHandle {
    fn fresh() -> Result<Self, String> {
        let mut bytes = [0_u8; 16];
        getrandom::fill(&mut bytes)
            .map_err(|e| format!("No random handle could be made for the capture ({e})."))?;
        let hex: String = bytes.iter().map(|b| format!("{b:02x}")).collect();
        Ok(Self(format!("cap_{hex}")))
    }
}

struct Held {
    handle: CaptureHandle,
    at: Instant,
    shot: Shot,
}

/// The held captures, in the order they were put. Shared app state.
#[derive(Default)]
pub(crate) struct Captures(Mutex<VecDeque<Held>>);

impl Captures {
    /// Holds `shot`, taken at `now`, and answers its handle. Drops the expired ones and, past
    /// [`MAX_HELD`], the oldest.
    pub(crate) fn put(&self, shot: Shot, now: Instant) -> Result<CaptureHandle, String> {
        let handle = CaptureHandle::fresh()?;
        let mut held = self.lock()?;
        drop_expired(&mut held, now);
        while held.len() >= MAX_HELD {
            held.pop_front();
        }
        held.push_back(Held {
            handle: handle.clone(),
            at: now,
            shot,
        });
        Ok(handle)
    }

    /// The capture under `handle`, removed; `None` when it was never put, was taken already,
    /// expired or was pushed out.
    pub(crate) fn take(&self, handle: &CaptureHandle, now: Instant) -> Option<Shot> {
        let mut held = self.lock().ok()?;
        drop_expired(&mut held, now);
        let at = held.iter().position(|h| &h.handle == handle)?;
        held.remove(at).map(|h| h.shot)
    }

    /// Drops what expired by `now`, so an untaken screen does not stay in memory until the next
    /// capture.
    pub(crate) fn drop_expired(&self, now: Instant) {
        if let Ok(mut held) = self.lock() {
            drop_expired(&mut held, now);
        }
    }

    fn lock(&self) -> Result<std::sync::MutexGuard<'_, VecDeque<Held>>, String> {
        self.0
            .lock()
            .map_err(|_| "The held captures are unavailable.".to_owned())
    }
}

fn drop_expired(held: &mut VecDeque<Held>, now: Instant) {
    held.retain(|h| now.saturating_duration_since(h.at) < EXPIRY);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn shot(width: u32) -> Shot {
        Shot {
            png: vec![1, 2, 3],
            width,
            height: 1,
            scale: 1.0,
        }
    }

    #[test]
    fn a_capture_is_taken_once() {
        let captures = Captures::default();
        let now = Instant::now();
        let handle = captures.put(shot(7), now).expect("held");
        assert_eq!(captures.take(&handle, now).map(|s| s.width), Some(7));
        assert_eq!(captures.take(&handle, now), None);
    }

    #[test]
    fn a_capture_expires_after_thirty_seconds() {
        let captures = Captures::default();
        let now = Instant::now();
        let kept = captures.put(shot(1), now).expect("held");
        let lost = captures.put(shot(2), now).expect("held");
        let just_before = now + EXPIRY - Duration::from_millis(1);
        assert!(captures.take(&kept, just_before).is_some());
        assert_eq!(captures.take(&lost, now + EXPIRY), None);
    }

    #[test]
    fn dropping_the_expired_frees_them_without_a_take() {
        let captures = Captures::default();
        let now = Instant::now();
        let handle = captures.put(shot(1), now).expect("held");
        captures.drop_expired(now + EXPIRY);
        assert_eq!(captures.0.lock().expect("lock").len(), 0);
        assert_eq!(captures.take(&handle, now), None);
    }

    #[test]
    fn a_third_capture_pushes_out_the_oldest() {
        let captures = Captures::default();
        let now = Instant::now();
        let first = captures.put(shot(1), now).expect("held");
        let second = captures.put(shot(2), now).expect("held");
        let third = captures.put(shot(3), now).expect("held");
        assert_eq!(captures.take(&first, now), None);
        assert_eq!(captures.take(&second, now).map(|s| s.width), Some(2));
        assert_eq!(captures.take(&third, now).map(|s| s.width), Some(3));
    }

    #[test]
    fn handles_are_unguessable_and_distinct() {
        let a = CaptureHandle::fresh().expect("random");
        let b = CaptureHandle::fresh().expect("random");
        assert_ne!(a, b);
        assert!(a.0.starts_with("cap_") && a.0.len() == 36, "{}", a.0);
        let unknown = CaptureHandle("cap_unknown".into());
        assert_eq!(Captures::default().take(&unknown, Instant::now()), None);
    }
}
