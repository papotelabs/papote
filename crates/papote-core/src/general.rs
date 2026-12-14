//! Papote-wide settings of this computer that belong to no workspace (Settings › General):
//! "New workspaces go in", the folder where `papote.create_workspace` makes a new or cloned
//! workspace's folder (`<it>/<slug>`) when no path is given; and the auto title, whether a new
//! conversation's first message is given a short title by a model and which model writes it
//! ([`crate::engine::Engine::auto_title`]); a compaction retitles by the same two
//! ([`crate::engine::Engine::compact`]); and the two limits of automated runs, how many go
//! on at once and how many are kept of each automation (wiki: Automated notes › Limits).
//!
//! The server keeps them in `general.json` in its data folder ([`FILE_NAME`]), as the
//! experimental flags are kept, and answers `general.get` / `general.set`; every window hears
//! `general.changed` ([`GENERAL_CHANGED`]) with the whole [`GeneralSettingsView`]. Pure: the
//! file and the home folder are the server's.

use crate::agent_file::{AgentModel, Tier};
use serde::{Deserialize, Serialize};
use std::ops::RangeInclusive;
use ts_rs::TS;

/// The file's name in the server's data folder.
pub const FILE_NAME: &str = "general.json";

/// The server notification sent to every window when a setting changed; its params are the
/// whole [`GeneralSettingsView`] after the change.
pub const GENERAL_CHANGED: &str = "general.changed";

/// The folder under the person's home folder that new workspaces go in by default.
pub const DEFAULT_FOLDER_NAME: &str = "Papote";

/// The model that writes a conversation's title unless the person picked another: the `fast`
/// tier, mapped on the conversation's provider.
pub const DEFAULT_TITLE_MODEL: AgentModel = AgentModel::Tier { tier: Tier::Fast };

/// The settings as stored. A field absent or `null` is its default; a field this build does not
/// know is ignored, so a newer build's file still reads.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase", default)]
#[ts(export)]
pub struct GeneralSettings {
    /// "New workspaces go in": an absolute folder; `null` for the default (the person's home
    /// folder and `Papote`).
    pub new_workspaces_folder: Option<String>,
    /// Whether a new conversation's first message is given a title by a model, and a
    /// compacted conversation a new one; `null` for the default (on).
    pub auto_title: Option<bool>,
    /// The model that writes that title, a tier or an exact `provider/model`; `null` for the
    /// default ([`DEFAULT_TITLE_MODEL`]).
    pub auto_title_model: Option<AgentModel>,
    /// How many automated runs go on at once, across Papote
    /// ([`AUTOMATION_CONCURRENCY_RANGE`]); `null` for the default
    /// ([`DEFAULT_AUTOMATION_CONCURRENCY`]).
    pub automation_concurrency: Option<u32>,
    /// How many runs are kept of each automation ([`AUTOMATION_RUNS_KEPT_RANGE`]); `null` for
    /// the default ([`DEFAULT_AUTOMATION_RUNS_KEPT`]).
    pub automation_runs_kept: Option<u32>,
}

/// The automated runs going on at once across Papote, unless the person set another number
/// (wiki: Automated notes › Limits).
pub const DEFAULT_AUTOMATION_CONCURRENCY: u32 = 2;
/// What `automationConcurrency` may be.
pub const AUTOMATION_CONCURRENCY_RANGE: RangeInclusive<u32> = 1..=8;
/// The runs kept of each automation, unless the person set another number.
pub const DEFAULT_AUTOMATION_RUNS_KEPT: u32 = 5;
/// What `automationRunsKept` may be.
pub const AUTOMATION_RUNS_KEPT_RANGE: RangeInclusive<u32> = 1..=50;

/// `value`, else `default`, held within `range`: a file edited by hand never sets a limit
/// the methods would refuse.
fn within(value: Option<u32>, default: u32, range: &RangeInclusive<u32>) -> u32 {
    value.unwrap_or(default).clamp(*range.start(), *range.end())
}

impl GeneralSettings {
    /// The automated runs that may go on at once: as saved, else
    /// [`DEFAULT_AUTOMATION_CONCURRENCY`].
    pub fn automation_concurrency_now(&self) -> u32 {
        within(
            self.automation_concurrency,
            DEFAULT_AUTOMATION_CONCURRENCY,
            &AUTOMATION_CONCURRENCY_RANGE,
        )
    }

    /// The runs kept of each automation: as saved, else [`DEFAULT_AUTOMATION_RUNS_KEPT`].
    pub fn automation_runs_kept_now(&self) -> u32 {
        within(
            self.automation_runs_kept,
            DEFAULT_AUTOMATION_RUNS_KEPT,
            &AUTOMATION_RUNS_KEPT_RANGE,
        )
    }

    /// Whether the auto title is on: as saved, else on.
    pub fn auto_title_on(&self) -> bool {
        self.auto_title.unwrap_or(true)
    }

    /// The model that writes titles: as saved, else [`DEFAULT_TITLE_MODEL`].
    pub fn title_model(&self) -> AgentModel {
        self.auto_title_model.clone().unwrap_or(DEFAULT_TITLE_MODEL)
    }

    /// These settings with `patch` applied: a field absent from it is kept, `null` puts its
    /// default back.
    pub fn patched(&self, patch: &GeneralSetParams) -> Self {
        let mut next = self.clone();
        if let Some(folder) = &patch.new_workspaces_folder {
            next.new_workspaces_folder.clone_from(folder);
        }
        if let Some(on) = patch.auto_title {
            next.auto_title = on;
        }
        if let Some(model) = &patch.auto_title_model {
            next.auto_title_model.clone_from(model);
        }
        if let Some(runs) = patch.automation_concurrency {
            next.automation_concurrency = runs;
        }
        if let Some(kept) = patch.automation_runs_kept {
            next.automation_runs_kept = kept;
        }
        next
    }

    /// What the shell is shown: the folder as saved beside `default_folder`, the default it
    /// falls back on, and the auto title in force.
    pub fn view(&self, default_folder: Option<String>) -> GeneralSettingsView {
        GeneralSettingsView {
            new_workspaces_folder: self.new_workspaces_folder.clone(),
            default_new_workspaces_folder: default_folder,
            auto_title: self.auto_title_on(),
            auto_title_model: self.title_model(),
            automation_concurrency: self.automation_concurrency_now(),
            automation_runs_kept: self.automation_runs_kept_now(),
        }
    }
}

/// `general.set` params, a patch: a field absent is left as it is, `null` puts its default
/// back, a value sets it. Answers the [`GeneralSettingsView`] after the change.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[ts(export)]
pub struct GeneralSetParams {
    /// "New workspaces go in": an absolute local folder, made when first needed; `null` puts
    /// the default back (the home folder and `Papote`).
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        with = "crate::present"
    )]
    #[ts(optional, as = "Option<Option<String>>")]
    pub new_workspaces_folder: Option<Option<String>>,
    /// Whether a new conversation's first message is given a title by a model, and a
    /// compacted conversation a new one; `null` puts the default back (on).
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        with = "crate::present"
    )]
    #[ts(optional, as = "Option<Option<bool>>")]
    pub auto_title: Option<Option<bool>>,
    /// The model that writes that title: a tier, mapped on the conversation's provider, or an
    /// exact `provider/model`, which must be offered now; `null` puts the default back (the
    /// `fast` tier).
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        with = "crate::present"
    )]
    #[ts(optional, as = "Option<Option<AgentModel>>")]
    pub auto_title_model: Option<Option<AgentModel>>,
    /// How many automated runs go on at once across Papote, 1 to 8; `null` puts the default
    /// back (2). Runs going on are never stopped by a lower number.
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        with = "crate::present"
    )]
    #[ts(optional, as = "Option<Option<u32>>")]
    pub automation_concurrency: Option<Option<u32>>,
    /// How many runs are kept of each automation, 1 to 50; `null` puts the default back (5).
    /// It counts from each automation's next run.
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        with = "crate::present"
    )]
    #[ts(optional, as = "Option<Option<u32>>")]
    pub automation_runs_kept: Option<Option<u32>>,
}

impl GeneralSetParams {
    /// Refuses a number out of its range, naming the field: what `general.set` answers
    /// `-32602` with.
    pub fn check(&self) -> Result<(), String> {
        let ranged = [
            (
                "automationConcurrency",
                self.automation_concurrency,
                AUTOMATION_CONCURRENCY_RANGE,
            ),
            (
                "automationRunsKept",
                self.automation_runs_kept,
                AUTOMATION_RUNS_KEPT_RANGE,
            ),
        ];
        for (field, value, range) in ranged {
            if let Some(Some(n)) = value
                && !range.contains(&n)
            {
                let (least, most) = (range.start(), range.end());
                return Err(format!("{field} must be {least} to {most}, or null"));
            }
        }
        Ok(())
    }
}

/// What `general.get` and `general.set` answer and `general.changed` carries: the settings
/// in force, and for the folder the default it falls back on, so the shell can show both.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct GeneralSettingsView {
    /// "New workspaces go in" as saved; `null`: the default applies.
    pub new_workspaces_folder: Option<String>,
    /// The default of "New workspaces go in" on this computer (home folder and `Papote`);
    /// `null` when the home folder is not known.
    pub default_new_workspaces_folder: Option<String>,
    /// Whether a new conversation's first message is given a title by a model, and a
    /// compacted conversation a new one: as saved, else on.
    pub auto_title: bool,
    /// The model that writes that title: as saved, else the `fast` tier.
    pub auto_title_model: AgentModel,
    /// How many automated runs go on at once across Papote: as saved, else 2.
    pub automation_concurrency: u32,
    /// How many runs are kept of each automation: as saved, else 5.
    pub automation_runs_kept: u32,
}

impl Default for GeneralSettingsView {
    /// The view of the defaults, the home folder unknown.
    fn default() -> Self {
        GeneralSettings::default().view(None)
    }
}

impl GeneralSettingsView {
    /// "New workspaces go in" in force: the saved folder, else the default.
    pub fn new_workspaces_folder_now(&self) -> Option<&str> {
        self.new_workspaces_folder
            .as_deref()
            .or(self.default_new_workspaces_folder.as_deref())
    }
}

/// Where the engine reads the settings as they stand now, at each use, so a change in
/// Settings › General counts from the next conversation. The server's holder implements it;
/// the core does no file IO.
pub trait GeneralSource: Send + Sync {
    /// The settings now.
    fn general(&self) -> GeneralSettings;
}

/// Fixed settings: the engine's default (the defaults) and tests.
impl GeneralSource for GeneralSettings {
    fn general(&self) -> GeneralSettings {
        self.clone()
    }
}

/// The settings in `text`, or why they cannot be read.
pub fn parse(text: &str) -> Result<GeneralSettings, String> {
    serde_json::from_str(crate::text_file::without_bom(text))
        .map_err(|e| format!("{FILE_NAME} could not be read: {e}"))
}

/// `settings` as the file's text.
pub fn to_text(settings: &GeneralSettings) -> String {
    serde_json::to_string_pretty(settings).unwrap_or_else(|_| "{}".to_owned())
}

#[cfg(test)]
#[path = "general_tests.rs"]
mod tests;
