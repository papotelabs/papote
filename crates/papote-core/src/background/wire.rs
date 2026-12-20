//! The shell's side of background activities: the methods `background.begin`,
//! `background.update` and `background.end`, by which a connection declares its own activities
//! (the shell's, the desktop app's, a plugin view's), and their params. The list itself is the
//! topic `background` ([`super::BackgroundSnapshot`]).
//!
//! An activity belongs to the connection that began it: only that connection changes or ends
//! it, and the server ends what it left when it closes.

use super::{BackgroundBegin, BackgroundEstimate, BackgroundSource, BackgroundUpdate, PapotePart};
use crate::ids::{BackgroundId, WorkspaceSlug};
use crate::plugin::names::PluginId;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

/// Begins an activity: [`BackgroundBeginParams`], answered [`BackgroundBeginResult`]. Also the
/// notification a plugin's backend sends ([`super::plugin`]).
pub const BACKGROUND_BEGIN: &str = "background.begin";
/// Changes one while it runs: [`BackgroundUpdateParams`], answered `{}`.
pub const BACKGROUND_UPDATE: &str = "background.update";
/// Ends one: [`BackgroundEndParams`], answered `{}`; ending one that ended already is no error.
pub const BACKGROUND_END: &str = "background.end";

/// The part of Papote a connection declares for.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "kebab-case")]
#[ts(export)]
pub enum BackgroundClientPart {
    /// The shell itself.
    #[default]
    Shell,
    /// The desktop app around it (an update downloading).
    App,
}

/// `background.begin` params.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[ts(export)]
pub struct BackgroundBeginParams {
    /// The workspace it belongs to; absent when it is tied to none. Required with `plugin`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub workspace: Option<WorkspaceSlug>,
    /// The plugin whose view declares it, relayed by the shell; absent for Papote's own.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub plugin: Option<PluginId>,
    /// Which part of Papote declares it, `shell` when absent; not with `plugin`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub part: Option<BackgroundClientPart>,
    /// What is being done, in a few plain words; cut at 80 characters.
    pub label: String,
    /// More about it; cut at 200 characters.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub detail: Option<String>,
    /// When it is expected to end.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub estimate: Option<BackgroundEstimate>,
    /// How far it is, from 0 to 1.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub progress: Option<f64>,
}

impl BackgroundBeginParams {
    /// What to begin; `Err` says which fields do not go together.
    pub fn into_begin(self) -> Result<BackgroundBegin, String> {
        let source = match (self.plugin, self.part) {
            (Some(_), Some(_)) => return Err("give `plugin` or `part`, not both".into()),
            (Some(_), None) if self.workspace.is_none() => {
                return Err("`plugin` needs `workspace`".into());
            }
            (Some(plugin), None) => BackgroundSource::plugin(plugin),
            (None, part) => BackgroundSource::papote(match part.unwrap_or_default() {
                BackgroundClientPart::Shell => PapotePart::Shell,
                BackgroundClientPart::App => PapotePart::App,
            }),
        };
        Ok(BackgroundBegin {
            source,
            workspace: self.workspace,
            label: self.label,
            detail: self.detail,
            estimate: self.estimate,
            progress: self.progress,
        })
    }
}

/// `background.begin` result.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct BackgroundBeginResult {
    /// The activity's id, for `background.update` and `background.end`.
    pub id: BackgroundId,
}

/// `background.update` params, a patch: a field absent is left as it is; `null` clears the
/// detail, the estimate or the progress.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[ts(export)]
pub struct BackgroundUpdateParams {
    /// The activity, begun by this connection.
    pub id: BackgroundId,
    /// The new label.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub label: Option<String>,
    /// The new detail.
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        with = "crate::present"
    )]
    #[ts(optional, as = "Option<Option<String>>")]
    pub detail: Option<Option<String>>,
    /// The new estimate.
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        with = "crate::present"
    )]
    #[ts(optional, as = "Option<Option<BackgroundEstimate>>")]
    pub estimate: Option<Option<BackgroundEstimate>>,
    /// The new progress, from 0 to 1.
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        with = "crate::present"
    )]
    #[ts(optional, as = "Option<Option<f64>>")]
    pub progress: Option<Option<f64>>,
}

impl BackgroundUpdateParams {
    /// The activity and what to change of it.
    pub fn into_update(self) -> (BackgroundId, BackgroundUpdate) {
        let update = BackgroundUpdate {
            label: self.label,
            detail: self.detail,
            estimate: self.estimate,
            progress: self.progress,
        };
        (self.id, update)
    }
}

/// `background.end` params.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[ts(export)]
pub struct BackgroundEndParams {
    /// The activity, begun by this connection.
    pub id: BackgroundId,
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn begin(value: serde_json::Value) -> Result<BackgroundBegin, String> {
        serde_json::from_value::<BackgroundBeginParams>(value)
            .map_err(|e| e.to_string())?
            .into_begin()
    }

    #[test]
    fn a_begin_is_the_shells_unless_it_names_a_part_or_a_plugin() {
        let own = begin(json!({ "label": "Loading the font" })).unwrap();
        assert_eq!(own.source, BackgroundSource::papote(PapotePart::Shell));
        assert_eq!(own.workspace, None);
        let app = begin(json!({ "label": "Downloading the update", "part": "app",
            "estimate": { "remainingMs": 60_000 }, "progress": 0.1 }))
        .unwrap();
        assert_eq!(app.source, BackgroundSource::papote(PapotePart::App));
        assert_eq!(app.estimate, Some(BackgroundEstimate::RemainingMs(60_000)));
        let view =
            begin(json!({ "label": "Drawing", "plugin": "map", "workspace": "dev" })).unwrap();
        assert_eq!(
            view.source,
            BackgroundSource::plugin(PluginId::parse("map").unwrap())
        );
    }

    #[test]
    fn a_begin_that_does_not_hold_together_is_refused() {
        assert!(begin(json!({ "label": "x", "plugin": "map" })).is_err());
        assert!(
            begin(json!({ "label": "x", "plugin": "map", "workspace": "dev", "part": "app" }))
                .is_err()
        );
        assert!(begin(json!({})).is_err());
        assert!(begin(json!({ "label": "x", "source": "core" })).is_err());
        assert!(begin(json!({ "label": "x", "part": "server" })).is_err());
    }

    #[test]
    fn an_update_tells_a_cleared_field_from_one_left_alone() {
        let id = format!("bg_{}", "0".repeat(26));
        let p: BackgroundUpdateParams =
            serde_json::from_value(json!({ "id": id, "detail": null, "progress": 0.5 })).unwrap();
        let (_, update) = p.into_update();
        assert_eq!(update.label, None);
        assert_eq!(update.detail, Some(None));
        assert_eq!(update.estimate, None);
        assert_eq!(update.progress, Some(Some(0.5)));
    }
}
