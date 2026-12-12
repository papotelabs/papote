//! Fixtures shared by the tests of the update machine and of [`crate::updater`]: an offered
//! update, and a machine moved to each [`Stage`].

use super::{Machine, Offered};

/// An update the feed offers: `v`, with notes.
pub(crate) fn offered(v: &str) -> Offered {
    Offered {
        version: v.into(),
        notes: Some("notes".into()),
        date: None,
    }
}

/// Each state a machine reaches, named for the tests' loops and messages.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Stage {
    Idle,
    Checking,
    Available,
    Downloading,
    Ready,
    Error,
    NotConfigured,
}

impl Stage {
    /// Every stage, in the order an update goes through them.
    pub(crate) const ALL: [Stage; 7] = [
        Stage::Idle,
        Stage::Checking,
        Stage::Available,
        Stage::Downloading,
        Stage::Ready,
        Stage::Error,
        Stage::NotConfigured,
    ];
}

/// A machine moved along the allowed path to `stage` (an update of 1.0.0, offered at 1).
pub(crate) fn machine_in(stage: Stage) -> Machine {
    if stage == Stage::NotConfigured {
        return Machine::new(Err("no key".into()));
    }
    let mut m = Machine::new(Ok(()));
    if stage == Stage::Idle {
        return m;
    }
    m.start_check();
    match stage {
        Stage::Checking => return m,
        Stage::Error => {
            m.failed("offline".into());
            return m;
        }
        _ => m.checked(Some(offered("1.0.0")), 1),
    }
    if stage == Stage::Available {
        return m;
    }
    let _ = m.start_download();
    if stage == Stage::Ready {
        m.downloaded(None);
    }
    m
}
