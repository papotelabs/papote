//! Where an update of Papote stands, as the shell shows it, and the moves allowed between
//! states. Pure: no network, no clock of its own (times are passed in), so it is tested alone.
//!
//! The rules it holds:
//! - a check never installs and never downloads by itself;
//! - only an offered update ([`UpdateState::Available`]) can be downloaded, and only a downloaded
//!   one ([`UpdateState::Ready`]) installed;
//! - while a download runs, or once one is ready, a check is skipped: there is already an
//!   update in hand;
//! - a build that cannot update ([`UpdateState::NotConfigured`]) stays so.

use crate::update_settings::UpdateChannel;
use serde::Serialize;
use std::time::Duration;
use ts_rs::TS;

/// How often a `start-and-daily` app checks while it runs.
const DAILY: Duration = Duration::from_secs(24 * 60 * 60);

/// What a download says when no update is offered to download.
pub const NOTHING_TO_DOWNLOAD: &str = "There is no Papote update to download: check first.";

/// What an install says when no downloaded update is in hand.
pub const NOTHING_TO_INSTALL: &str = "There is no Papote update to install.";

/// Where Papote's own update stands. Serialized with a `kind` tag, e.g.
/// `{"kind":"downloading","version":"0.3.0","done":1024,"total":4096}`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(tag = "kind", rename_all = "kebab-case")]
#[ts(export)]
pub enum UpdateState {
    /// Nothing to install is known: not checked yet, or up to date (see `lastChecked`).
    Idle,
    /// Looking at the channel's feed.
    Checking,
    /// A newer version is offered and not downloaded.
    Available {
        /// The version offered.
        version: String,
        /// Its release notes, as the feed gives them.
        notes: Option<String>,
        /// Its publication date (RFC 3339), as the feed gives it.
        date: Option<String>,
    },
    /// The installer is being downloaded.
    Downloading {
        /// The version being downloaded.
        version: String,
        /// Bytes received.
        #[ts(type = "number")]
        done: u64,
        /// Bytes expected, when the server says.
        #[ts(type = "number | null")]
        total: Option<u64>,
    },
    /// Downloaded and verified; waits for Install (or for quitting, under `on-quit`).
    Ready {
        /// The version ready to install.
        version: String,
        /// Its release notes.
        notes: Option<String>,
    },
    /// The last check, download or install failed; checking again starts over.
    Error {
        /// What went wrong, for the person.
        message: String,
    },
    /// This build cannot update itself; nothing will change that while it runs.
    NotConfigured {
        /// Why, for the person.
        message: String,
    },
}

/// What the shell gets from every update command and from the `update-status` event.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct UpdateStatus {
    /// Orders the statuses: each one the app answers or emits carries a value strictly greater
    /// than the one before (assigned under the update lock, starting at 1). Events are sent
    /// after the lock is released, so they may arrive out of order; the shell keeps the status
    /// with the highest `seq` and drops any lower one (a late progress event after Cancel).
    #[ts(type = "number")]
    pub seq: u64,
    /// The running Papote's version.
    pub version: String,
    /// The channel followed.
    pub channel: UpdateChannel,
    /// When the last successful check ended, in milliseconds since the Unix epoch.
    #[ts(type = "number | null")]
    pub last_checked: Option<u64>,
    /// Where the update stands.
    pub state: UpdateState,
}

/// The update the feed offers, as a check accepted it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Offered {
    /// The version offered.
    pub version: String,
    /// Its release notes.
    pub notes: Option<String>,
    /// Its publication date.
    pub date: Option<String>,
}

/// Whether to go to the network for a check.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CheckStart {
    /// Check now.
    Go,
    /// Do not: a check runs, an update is in hand, or the build cannot update.
    Skip,
}

/// The state and the time of the last successful check, with the allowed moves. A move that
/// is not allowed returns the sentence to show, and changes nothing.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Machine {
    state: UpdateState,
    last_checked: Option<u64>,
    /// An install has started and has not failed. Not a state of its own (the shell keeps
    /// showing `ready`), but a second install must never run beside the first.
    installing: bool,
}

impl Machine {
    /// A machine for a build that can update (`Ok`) or cannot (`Err(why)`).
    pub fn new(configured: Result<(), String>) -> Self {
        let state = match configured {
            Ok(()) => UpdateState::Idle,
            Err(message) => UpdateState::NotConfigured { message },
        };
        Machine {
            state,
            last_checked: None,
            installing: false,
        }
    }

    /// The current state.
    pub fn state(&self) -> &UpdateState {
        &self.state
    }

    /// When the last successful check ended (ms since the epoch).
    pub fn last_checked(&self) -> Option<u64> {
        self.last_checked
    }

    /// Starts a check if one makes sense now.
    pub fn start_check(&mut self) -> CheckStart {
        match self.state {
            UpdateState::Idle | UpdateState::Available { .. } | UpdateState::Error { .. } => {
                self.state = UpdateState::Checking;
                CheckStart::Go
            }
            UpdateState::Checking
            | UpdateState::Downloading { .. }
            | UpdateState::Ready { .. }
            | UpdateState::NotConfigured { .. } => CheckStart::Skip,
        }
    }

    /// A check ended at `now_ms`: the update offered, or nothing newer.
    pub fn checked(&mut self, offered: Option<Offered>, now_ms: u64) {
        if self.state != UpdateState::Checking {
            return;
        }
        self.last_checked = Some(now_ms);
        self.state = offered.map_or(UpdateState::Idle, UpdateState::from);
    }

    /// A check, download or install failed.
    pub fn failed(&mut self, message: String) {
        self.installing = false;
        if !matches!(self.state, UpdateState::NotConfigured { .. }) {
            self.state = UpdateState::Error { message };
        }
    }

    /// Starts downloading the update offered.
    pub fn start_download(&mut self) -> Result<(), String> {
        match &self.state {
            UpdateState::Available { version, .. } => {
                self.state = UpdateState::Downloading {
                    version: version.clone(),
                    done: 0,
                    total: None,
                };
                Ok(())
            }
            UpdateState::Downloading { .. } => {
                Err("Papote's update is already downloading.".into())
            }
            UpdateState::Ready { .. } => Err("Papote's update is already downloaded.".into()),
            UpdateState::NotConfigured { message } => Err(message.clone()),
            _ => Err(NOTHING_TO_DOWNLOAD.into()),
        }
    }

    /// Download progress: `done` bytes of `total`.
    pub fn progress(&mut self, done: u64, total: Option<u64>) {
        if let UpdateState::Downloading {
            done: d, total: t, ..
        } = &mut self.state
        {
            *d = done;
            *t = total;
        }
    }

    /// The download ended and the installer's signature was verified.
    pub fn downloaded(&mut self, notes: Option<String>) {
        if let UpdateState::Downloading { version, .. } = &self.state {
            self.state = UpdateState::Ready {
                version: version.clone(),
                notes,
            };
        }
    }

    /// The download was cancelled: back to the update offered, so it can be downloaded again.
    pub fn cancelled(&mut self, offered: Offered) {
        if matches!(self.state, UpdateState::Downloading { .. }) {
            self.state = offered.into();
        }
    }

    /// Whether an install may start now.
    pub fn can_install(&self) -> Result<(), String> {
        match &self.state {
            UpdateState::Ready { .. } if self.installing => {
                Err("Papote's update is already installing.".into())
            }
            UpdateState::Ready { .. } => Ok(()),
            UpdateState::Available { .. } => Err("Download Papote's update first.".into()),
            UpdateState::Downloading { .. } => Err("Papote's update is still downloading.".into()),
            UpdateState::NotConfigured { message } => Err(message.clone()),
            _ => Err(NOTHING_TO_INSTALL.into()),
        }
    }

    /// Starts an install. Until it fails, every other install (a second click, the exit hook)
    /// is refused.
    pub fn start_install(&mut self) -> Result<(), String> {
        self.can_install()?;
        self.installing = true;
        Ok(())
    }

    /// The channel changed: what was offered or downloaded belongs to the other channel.
    pub fn channel_changed(&mut self) {
        if !matches!(self.state, UpdateState::NotConfigured { .. }) {
            self.state = UpdateState::Idle;
            self.last_checked = None;
        }
    }
}

impl From<Offered> for UpdateState {
    /// The update the feed offers, not downloaded.
    fn from(offered: Offered) -> Self {
        UpdateState::Available {
            version: offered.version,
            notes: offered.notes,
            date: offered.date,
        }
    }
}

/// Whether a `start-and-daily` app is due for a check: never checked, or the last success is a
/// day old (a clock gone backwards counts as due, rather than never checking again).
pub fn check_due(last_checked_ms: Option<u64>, now_ms: u64) -> bool {
    match last_checked_ms {
        None => true,
        Some(last) => {
            now_ms < last || now_ms - last >= u64::try_from(DAILY.as_millis()).unwrap_or(u64::MAX)
        }
    }
}

/// Whether download progress is worth an event: each whole percent, or each MiB when the
/// size is unknown, and always the last byte. Keeps the shell from being flooded per chunk.
pub fn worth_reporting(before: u64, now: u64, total: Option<u64>) -> bool {
    const MIB: u64 = 1024 * 1024;
    match total {
        // Reaching the total is reported once, not again for every chunk a server sends past
        // the size it announced.
        Some(t) if t > 0 => {
            (before < t && now >= t)
                || before.saturating_mul(100) / t != now.saturating_mul(100) / t
        }
        _ => before / MIB != now / MIB,
    }
}

#[cfg(test)]
#[path = "update_state_fixtures.rs"]
pub(crate) mod fixtures;

#[cfg(test)]
mod tests {
    use super::fixtures::offered;
    use super::*;

    #[test]
    fn a_check_finds_then_downloads_then_is_ready() {
        let mut m = Machine::new(Ok(()));
        assert_eq!(m.start_check(), CheckStart::Go);
        assert_eq!(m.state(), &UpdateState::Checking);
        m.checked(Some(offered("0.3.0")), 10);
        assert_eq!(m.last_checked(), Some(10));
        assert!(matches!(m.state(), UpdateState::Available { version, .. } if version == "0.3.0"));
        assert!(
            m.can_install().is_err(),
            "a check never leads to an install"
        );

        assert_eq!(m.start_download(), Ok(()));
        m.progress(5, Some(10));
        assert_eq!(
            m.state(),
            &UpdateState::Downloading {
                version: "0.3.0".into(),
                done: 5,
                total: Some(10)
            }
        );
        assert_eq!(m.start_check(), CheckStart::Skip);
        m.downloaded(Some("n".into()));
        assert_eq!(m.can_install(), Ok(()));
        assert!(matches!(m.state(), UpdateState::Ready { version, .. } if version == "0.3.0"));
        assert_eq!(m.start_check(), CheckStart::Skip);
    }

    #[test]
    fn nothing_newer_is_idle_with_a_time() {
        let mut m = Machine::new(Ok(()));
        m.start_check();
        m.checked(None, 42);
        assert_eq!(m.state(), &UpdateState::Idle);
        assert_eq!(m.last_checked(), Some(42));
    }

    #[test]
    fn a_failed_check_keeps_the_last_success_and_can_retry() {
        let mut m = Machine::new(Ok(()));
        m.start_check();
        m.checked(None, 1);
        m.start_check();
        m.failed("offline".into());
        assert_eq!(
            m.state(),
            &UpdateState::Error {
                message: "offline".into()
            }
        );
        assert_eq!(m.last_checked(), Some(1));
        assert_eq!(m.start_check(), CheckStart::Go);
    }

    #[test]
    fn download_and_install_need_their_state() {
        let mut m = Machine::new(Ok(()));
        assert!(m.start_download().is_err());
        assert!(m.can_install().is_err());
        m.start_check();
        m.checked(Some(offered("1.0.0")), 1);
        m.start_download().unwrap();
        assert!(m.start_download().is_err());
        m.cancelled(offered("1.0.0"));
        assert!(matches!(m.state(), UpdateState::Available { .. }));
    }

    #[test]
    fn not_configured_stays_so() {
        let mut m = Machine::new(Err("No release repository is configured.".into()));
        assert_eq!(m.start_check(), CheckStart::Skip);
        m.failed("x".into());
        m.channel_changed();
        assert_eq!(
            m.start_download().unwrap_err(),
            "No release repository is configured."
        );
        assert!(matches!(m.state(), UpdateState::NotConfigured { .. }));
    }

    #[test]
    fn changing_channel_forgets_what_was_found() {
        let mut m = Machine::new(Ok(()));
        m.start_check();
        m.checked(Some(offered("0.3.0-beta.1")), 5);
        m.channel_changed();
        assert_eq!(m.state(), &UpdateState::Idle);
        assert_eq!(m.last_checked(), None);
    }

    #[test]
    fn daily_checks_are_due_after_a_day() {
        let day = 24 * 60 * 60 * 1000;
        assert!(check_due(None, 0));
        assert!(!check_due(Some(1000), 1000 + day - 1));
        assert!(check_due(Some(1000), 1000 + day));
        assert!(check_due(Some(5000), 10), "a clock gone backwards is due");
    }

    #[test]
    fn progress_is_reported_per_percent_or_mib() {
        assert!(!worth_reporting(0, 5, Some(1000)));
        assert!(worth_reporting(5, 10, Some(1000)));
        assert!(worth_reporting(990, 1000, Some(1000)));
        assert!(!worth_reporting(0, 1000, None));
        assert!(worth_reporting(1024 * 1024 - 1, 1024 * 1024, None));
    }

    #[test]
    fn the_state_serializes_with_a_kind() {
        let s = UpdateStatus {
            seq: 3,
            version: "0.2.0".into(),
            channel: UpdateChannel::Stable,
            last_checked: None,
            state: UpdateState::NotConfigured {
                message: "m".into(),
            },
        };
        assert_eq!(
            serde_json::to_value(&s).unwrap(),
            serde_json::json!({
                "seq": 3,
                "version": "0.2.0",
                "channel": "stable",
                "lastChecked": null,
                "state": {"kind": "not-configured", "message": "m"}
            })
        );
    }
}

#[cfg(test)]
#[path = "update_state_hostile.rs"]
mod hostile;
