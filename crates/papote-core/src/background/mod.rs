//! Background activities: the work Papote or a plugin does that no conversation shows (a
//! plugin being compiled, a repository being cloned, a source being fetched), told to the
//! person by the tray at the end of the status bar. Agent turns are not activities: the
//! conversation list shows those.
//!
//! Anything declares one: Papote's own code through a [`BackgroundGuard`]
//! ([`BackgroundRegistry::scope`]), the shell through the `background.*` methods ([`wire`]), a
//! plugin's backend through its `background.*` notifications ([`plugin`]). The
//! [`BackgroundRegistry`] keeps those running now and publishes them on the topic `background`
//! ([`BackgroundSnapshot`]). Nothing is stored: activities end with the server.
//!
//! An activity only displays, so declaring one needs no permission. What bounds a plugin
//! instead: its texts are put on one line, stripped of hidden characters and cut
//! ([`MAX_LABEL`], [`MAX_DETAIL`]); it holds at most [`MAX_PER_PLUGIN`] at once per workspace;
//! and its activities end when its process does.

use crate::card_text::is_hidden;
use crate::ids::{BackgroundId, WorkspaceSlug};
use crate::plugin::names::PluginId;
use crate::plugin::plugin_text::one_line_within;
use crate::time::Timestamp;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

pub mod plugin;
mod registry;
pub mod wire;

pub use registry::{BackgroundGuard, BackgroundOwner, BackgroundRegistry};

/// The longest label, in characters; a longer one is cut with `…`.
pub const MAX_LABEL: usize = 80;
/// The longest detail, in characters; a longer one is cut with `…`.
pub const MAX_DETAIL: usize = 200;
/// Most activities one plugin runs at once in one workspace.
pub const MAX_PER_PLUGIN: usize = 8;
/// Most activities one part of Papote runs at once in one workspace (or outside any).
pub const MAX_PER_PART: usize = 32;
/// Most activities at once, all sources together: the snapshot never holds more slots.
pub const MAX_TOTAL: usize = 256;
/// The furthest an estimate may reach from now, in milliseconds (a week).
pub const MAX_ESTIMATE_MS: u64 = 7 * 24 * 3600 * 1000;

/// A part of Papote that declares activities.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, TS)]
#[serde(rename_all = "kebab-case")]
#[ts(export)]
pub enum PapotePart {
    /// The core's engine.
    Core,
    /// The server: sources, installs, clones.
    Server,
    /// The plugin host: a plugin compiled or started.
    PluginHost,
    /// The shell, through `background.begin`.
    Shell,
    /// The desktop app (an update downloading), through the shell's `background.begin`.
    App,
}

/// Who declared an activity. Serialised with a `kind` tag (`"papote"`, `"plugin"`).
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize, TS)]
#[serde(tag = "kind", rename_all = "kebab-case")]
#[ts(export)]
pub enum BackgroundSource {
    /// Papote itself.
    Papote {
        /// Which part of it.
        part: PapotePart,
    },
    /// A plugin: its backend, or one of its views through the shell.
    Plugin {
        /// The plugin.
        plugin: PluginId,
    },
}

impl BackgroundSource {
    /// Papote's `part`.
    pub fn papote(part: PapotePart) -> Self {
        Self::Papote { part }
    }

    /// The plugin `plugin`.
    pub fn plugin(plugin: PluginId) -> Self {
        Self::Plugin { plugin }
    }

    /// Most activities this source runs at once in one workspace.
    pub fn cap(&self) -> usize {
        match self {
            Self::Papote { .. } => MAX_PER_PART,
            Self::Plugin { .. } => MAX_PER_PLUGIN,
        }
    }
}

/// When an activity is expected to end, as its declarer says it. The registry keeps it as a
/// time ([`BackgroundActivity::expected_end_at`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum BackgroundEstimate {
    /// This many milliseconds from now: at the begin, the expected duration; on an update, what
    /// is still expected. At most [`MAX_ESTIMATE_MS`].
    RemainingMs(#[ts(type = "number")] u64),
    /// At this time.
    EndAt(Timestamp),
}

impl BackgroundEstimate {
    /// The expected end, read at `now`.
    pub fn end_at(self, now: Timestamp) -> Timestamp {
        let latest = now.0.saturating_add(MAX_ESTIMATE_MS as i64);
        match self {
            Self::RemainingMs(ms) => {
                Timestamp(now.0.saturating_add(ms.min(MAX_ESTIMATE_MS) as i64))
            }
            Self::EndAt(at) => Timestamp(at.0.min(latest)),
        }
    }
}

/// One activity running now, as the tray shows it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct BackgroundActivity {
    /// Its id, given by the registry.
    pub id: BackgroundId,
    /// Who declared it.
    pub source: BackgroundSource,
    /// The workspace it belongs to; `null` when it is tied to none.
    pub workspace: Option<WorkspaceSlug>,
    /// What is being done, in a few plain words: one line of at most 80 characters
    /// ([`MAX_LABEL`]).
    pub label: String,
    /// More about it (a path, a step): one line of at most 200 characters ([`MAX_DETAIL`]).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub detail: Option<String>,
    /// When it began, by the core's clock.
    pub started_at: Timestamp,
    /// When it is expected to end, when its declarer gave an estimate; it may be past.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub expected_end_at: Option<Timestamp>,
    /// How far it is, from 0 to 1, when its declarer says.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub progress: Option<f64>,
}

/// Snapshot of the topic `background`: the activities running now, of every workspace and of
/// none.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct BackgroundSnapshot {
    /// The activities **in slot order**, not in time order (order by `startedAt`), with `null`
    /// in the slot of one that ended. Patched with `set ["slots", i]`: the activity when it
    /// begins (the slot of an ended one, else one more at the end) and each time it changes,
    /// `null` when it ends. At most 256 slots ([`MAX_TOTAL`]).
    pub slots: Vec<Option<BackgroundActivity>>,
}

/// What begins an activity.
#[derive(Debug, Clone, PartialEq)]
pub struct BackgroundBegin {
    /// Who declares it.
    pub source: BackgroundSource,
    /// Its workspace; `None` when it is tied to none. A plugin's always has one.
    pub workspace: Option<WorkspaceSlug>,
    /// What is being done.
    pub label: String,
    /// More about it.
    pub detail: Option<String>,
    /// When it is expected to end.
    pub estimate: Option<BackgroundEstimate>,
    /// How far it is, from 0 to 1.
    pub progress: Option<f64>,
}

impl BackgroundBegin {
    /// An activity of `source` labelled `label`, tied to no workspace.
    pub fn new(source: BackgroundSource, label: impl Into<String>) -> Self {
        Self {
            source,
            workspace: None,
            label: label.into(),
            detail: None,
            estimate: None,
            progress: None,
        }
    }

    /// One of Papote's `part`.
    pub fn papote(part: PapotePart, label: impl Into<String>) -> Self {
        Self::new(BackgroundSource::papote(part), label)
    }

    /// In `workspace`.
    pub fn in_workspace(mut self, workspace: Option<WorkspaceSlug>) -> Self {
        self.workspace = workspace;
        self
    }

    /// With `detail`.
    pub fn with_detail(mut self, detail: impl Into<String>) -> Self {
        self.detail = Some(detail.into());
        self
    }

    /// Expected to end as `estimate` says.
    pub fn with_estimate(mut self, estimate: BackgroundEstimate) -> Self {
        self.estimate = Some(estimate);
        self
    }

    /// Already at `progress`.
    pub fn with_progress(mut self, progress: f64) -> Self {
        self.progress = Some(progress);
        self
    }
}

/// A change to a running activity: a field left `None` is kept as it is; `Some(None)` clears
/// the detail, the estimate or the progress.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct BackgroundUpdate {
    /// The new label.
    pub label: Option<String>,
    /// The new detail, or none any more.
    pub detail: Option<Option<String>>,
    /// The new estimate, or none any more.
    pub estimate: Option<Option<BackgroundEstimate>>,
    /// The new progress, or none any more.
    pub progress: Option<Option<f64>>,
}

impl BackgroundUpdate {
    /// Changes the label.
    pub fn with_label(mut self, label: impl Into<String>) -> Self {
        self.label = Some(label.into());
        self
    }

    /// Changes the detail; `None` clears it.
    pub fn with_detail(mut self, detail: Option<String>) -> Self {
        self.detail = Some(detail);
        self
    }

    /// Changes the estimate; `None` clears it.
    pub fn with_estimate(mut self, estimate: Option<BackgroundEstimate>) -> Self {
        self.estimate = Some(estimate);
        self
    }

    /// Changes the progress; `None` clears it.
    pub fn with_progress(mut self, progress: Option<f64>) -> Self {
        self.progress = Some(progress);
        self
    }
}

/// Why an activity was not begun or changed.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum BackgroundError {
    /// The label is empty once cleaned.
    #[error("a background activity needs a label")]
    NoLabel,
    /// A plugin's activity names no workspace.
    #[error("a plugin's background activity needs its workspace")]
    NoWorkspace,
    /// The source already runs as many as it may ([`BackgroundSource::cap`]).
    #[error("too many background activities at once: at most {0} per source and workspace")]
    TooMany(usize),
    /// [`MAX_TOTAL`] activities run already.
    #[error("too many background activities at once: at most {MAX_TOTAL} in all")]
    Full,
    /// No activity of this id or key belongs to the caller.
    #[error("no such background activity")]
    NotFound,
    /// The registry records nothing ([`BackgroundRegistry::detached`]).
    #[error("background activities are not recorded here")]
    Detached,
}

/// `text` as the tray shows it: hidden characters out (bidirectional controls, zero width,
/// control characters), on one line, cut to `max` characters; `None` when nothing is left.
pub(crate) fn clean(text: &str, max: usize) -> Option<String> {
    let shown: String = text.chars().filter(|c| !is_hidden(*c)).collect();
    one_line_within(&shown, max)
}

/// A progress as kept: within 0 to 1; `None` for a value that is no number.
pub(crate) fn clamp_progress(progress: f64) -> Option<f64> {
    progress.is_finite().then(|| progress.clamp(0.0, 1.0))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn texts_are_one_clean_line_cut_to_their_limit() {
        let spoofed = "Fetching\u{202E} origin\n\tnow\u{200B}\u{7}";
        assert_eq!(
            clean(spoofed, MAX_LABEL).as_deref(),
            Some("Fetching origin now")
        );
        let long = clean(&"x".repeat(500), MAX_LABEL).unwrap();
        assert_eq!(long.chars().count(), MAX_LABEL);
        assert!(long.ends_with('…'));
        assert_eq!(clean(" \u{200B}\n", MAX_LABEL), None);
    }

    #[test]
    fn a_progress_stays_within_zero_and_one() {
        assert_eq!(clamp_progress(0.25), Some(0.25));
        assert_eq!(clamp_progress(7.0), Some(1.0));
        assert_eq!(clamp_progress(-1.0), Some(0.0));
        assert_eq!(clamp_progress(f64::NAN), None);
        assert_eq!(clamp_progress(f64::INFINITY), None);
    }

    #[test]
    fn an_estimate_is_kept_as_a_time_at_most_a_week_away() {
        let now = Timestamp(1_000);
        assert_eq!(
            BackgroundEstimate::RemainingMs(500).end_at(now),
            Timestamp(1_500)
        );
        assert_eq!(
            BackgroundEstimate::EndAt(Timestamp(900)).end_at(now),
            Timestamp(900)
        );
        let latest = Timestamp(1_000 + MAX_ESTIMATE_MS as i64);
        assert_eq!(
            BackgroundEstimate::RemainingMs(u64::MAX).end_at(now),
            latest
        );
        assert_eq!(
            BackgroundEstimate::EndAt(Timestamp(i64::MAX)).end_at(now),
            latest
        );
    }

    #[test]
    fn the_wire_shapes_are_the_ones_the_shell_reads() {
        let plugin = PluginId::parse("git").unwrap();
        assert_eq!(
            serde_json::to_value(BackgroundSource::plugin(plugin)).unwrap(),
            json!({ "kind": "plugin", "plugin": "git" })
        );
        assert_eq!(
            serde_json::to_value(BackgroundSource::papote(PapotePart::PluginHost)).unwrap(),
            json!({ "kind": "papote", "part": "plugin-host" })
        );
        assert_eq!(
            serde_json::to_value(BackgroundEstimate::RemainingMs(5)).unwrap(),
            json!({ "remainingMs": 5 })
        );
        let end: BackgroundEstimate = serde_json::from_value(json!({ "endAt": 9 })).unwrap();
        assert_eq!(end, BackgroundEstimate::EndAt(Timestamp(9)));
    }
}
