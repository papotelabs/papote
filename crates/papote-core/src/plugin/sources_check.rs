//! What a check of a source leaves behind (wiki: Updates and distribution › Fetching, states
//! and what the person sees): in `sources.json`, when it was checked and which problem it
//! found ([`SourcesFile::record_check`]); in memory, what the row shows beside that
//! ([`SourceHealth`]: the plugin count, the root's fingerprint, the reason of a problem, the
//! date an expiry lapsed or a folder's copy was made), laid over the row by
//! [`SourceView::with_health`].
//!
//! **Rules:** a success clears the problem and `unreachableSince`; a failure keeps the
//! `unreachableSince` of the run of failures it continues, or starts one now. The count is shown
//! only for a source that is `ok`: one with a problem lists nothing (row 203 D8).

use super::sources::{SourceChannel, SourceId, SourceProblem, SourcesFile};
use super::sources_view::{SourceState, SourceView};
use crate::time::Timestamp;

/// What the last check of a source found beside what `sources.json` keeps. Not saved: the
/// next start checks again.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SourceHealth {
    /// How many plugins it offers on its channel, after a success.
    pub plugin_count: Option<u32>,
    /// The fingerprint of the root its metadata verified against (the catalogue's comes from
    /// the build's root until a check succeeds).
    pub root_fingerprint: Option<String>,
    /// Why the last check failed, for the person.
    pub message: Option<String>,
    /// When its signatures lapsed, for an `expired` source.
    pub expired_on: Option<Timestamp>,
    /// When a folder's copy was made, for an `ok` folder source ("made on <date>").
    pub made_on: Option<Timestamp>,
    /// The channel the count was taken on: a count of another channel is not shown.
    pub channel: Option<SourceChannel>,
}

impl SourcesFile {
    /// Records a check of `id` ended `now` with `problem` (`None`: it went well). `false` when
    /// the source is gone (removed while it was read): nothing is changed.
    pub fn record_check(
        &mut self,
        id: &SourceId,
        now: Timestamp,
        problem: Option<SourceProblem>,
    ) -> bool {
        let Some(source) = self.sources.iter_mut().find(|s| &s.id == id) else {
            return false;
        };
        source.last_checked = Some(now);
        source.problem = problem;
        source.unreachable_since = match problem {
            None => None,
            Some(_) => source.unreachable_since.or(Some(now)),
        };
        true
    }
}

impl SourceView {
    /// The row with what the last check found laid over it (see the module). `since` is the
    /// date the state's line names: when an `unreachable` run began, when an `expired` source
    /// lapsed, when an `ok` folder's copy was made.
    pub fn with_health(mut self, health: &SourceHealth) -> Self {
        if self.root_fingerprint.is_none() {
            self.root_fingerprint = health.root_fingerprint.clone();
        }
        match self.state {
            SourceState::Ok => {
                if health.channel == Some(self.channel) {
                    self.plugin_count = health.plugin_count;
                }
                self.since = health.made_on;
            }
            SourceState::Expired => {
                self.since = health.expired_on;
                self.message = health.message.clone();
            }
            SourceState::Unreachable | SourceState::Untrusted => {
                self.message = health.message.clone();
            }
            SourceState::NotConfigured | SourceState::Off | SourceState::Checking => {}
        }
        self
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::plugin::sources::SavedSource;
    use crate::plugin::sources_view::CatalogueConfig;

    fn configured() -> CatalogueConfig {
        CatalogueConfig {
            addresses: vec!["https://releases.papote.example".into()],
            root: Some(b"{}".to_vec()),
        }
    }

    fn catalogue_view(file: &SourcesFile) -> SourceView {
        file.view("papote", &configured()).unwrap()
    }

    #[test]
    fn the_row_shows_the_first_mirror_and_every_mirror_must_be_usable() {
        let mirrors = CatalogueConfig {
            addresses: vec![
                "https://a.papote.example".into(),
                "https://b.example".into(),
            ],
            ..configured()
        };
        let file = SourcesFile::default();
        let row = file.view("papote", &mirrors).unwrap();
        assert_eq!(row.address.as_deref(), Some("https://a.papote.example"));
        assert_eq!(mirrors.not_configured(), None);
        let one_bad = CatalogueConfig {
            addresses: vec!["https://a.papote.example".into(), "http://b.example".into()],
            ..configured()
        };
        assert!(one_bad.not_configured().unwrap().contains("https"));
    }

    #[test]
    fn a_success_clears_the_problem_and_a_failure_run_keeps_its_start() {
        let mut file = SourcesFile::default();
        let id = SourceId::catalogue();
        assert!(file.record_check(&id, Timestamp(10), Some(SourceProblem::Unreachable)));
        assert!(file.record_check(&id, Timestamp(20), Some(SourceProblem::Expired)));
        let s = file.get("papote").unwrap();
        assert_eq!(s.last_checked, Some(Timestamp(20)));
        assert_eq!(s.problem, Some(SourceProblem::Expired));
        assert_eq!(
            s.unreachable_since,
            Some(Timestamp(10)),
            "the run began at 10"
        );

        assert!(file.record_check(&id, Timestamp(30), None));
        let s = file.get("papote").unwrap();
        assert_eq!(
            (s.last_checked, s.problem, s.unreachable_since),
            (Some(Timestamp(30)), None, None)
        );
    }

    #[test]
    fn a_source_removed_meanwhile_is_left_alone() {
        let mut file = SourcesFile::default();
        let before = file.clone();
        let gone = SourceId::parse("acme").unwrap();
        assert!(!file.record_check(&gone, Timestamp(1), None));
        assert_eq!(file, before);
    }

    #[test]
    fn the_row_shows_the_count_only_when_ok_and_on_its_channel() {
        let mut file = SourcesFile::default();
        let health = SourceHealth {
            plugin_count: Some(133),
            root_fingerprint: Some("4f9a 33c1".into()),
            message: Some("timestamp metadata is expired".into()),
            expired_on: Some(Timestamp(5)),
            made_on: None,
            channel: Some(SourceChannel::Stable),
        };
        let checking = catalogue_view(&file).with_health(&health);
        assert_eq!(checking.state, SourceState::Checking);
        assert_eq!(checking.plugin_count, None);
        assert_eq!(checking.root_fingerprint.as_deref(), Some("4f9a 33c1"));

        file.record_check(&SourceId::catalogue(), Timestamp(9), None);
        let ok = catalogue_view(&file).with_health(&health);
        assert_eq!((ok.state, ok.plugin_count), (SourceState::Ok, Some(133)));
        assert_eq!((ok.since, ok.message), (None, None));

        let beta = SourceHealth {
            channel: Some(SourceChannel::Beta),
            ..health.clone()
        };
        assert_eq!(catalogue_view(&file).with_health(&beta).plugin_count, None);

        file.record_check(
            &SourceId::catalogue(),
            Timestamp(12),
            Some(SourceProblem::Expired),
        );
        let expired = catalogue_view(&file).with_health(&health);
        assert_eq!(expired.state, SourceState::Expired);
        assert_eq!(expired.plugin_count, None, "nothing is listed from it");
        assert_eq!(expired.since, Some(Timestamp(5)));
        assert_eq!(
            expired.message.as_deref(),
            Some("timestamp metadata is expired")
        );
    }

    #[test]
    fn a_saved_fingerprint_is_kept_and_a_folder_says_when_it_was_made() {
        let mut export = SavedSource::catalogue();
        export.id = SourceId::parse("export").unwrap();
        export.kind = super::super::sources::SourceKind::OfflineExport;
        export.name = "USB copy".into();
        export.badge = None;
        export.address = Some(if cfg!(windows) { "C:\\copy" } else { "/copy" }.into());
        export.root_fingerprint = Some("aaaa".into());
        export.last_checked = Some(Timestamp(3));
        let file = SourcesFile {
            sources: vec![export, SavedSource::catalogue()],
            ..SourcesFile::default()
        };
        file.check().unwrap();
        let health = SourceHealth {
            plugin_count: Some(2),
            root_fingerprint: Some("bbbb".into()),
            made_on: Some(Timestamp(1)),
            channel: Some(SourceChannel::Stable),
            ..SourceHealth::default()
        };
        let row = file
            .view("export", &configured())
            .unwrap()
            .with_health(&health);
        assert_eq!(row.root_fingerprint.as_deref(), Some("aaaa"));
        assert_eq!((row.plugin_count, row.since), (Some(2), Some(Timestamp(1))));
    }
}
