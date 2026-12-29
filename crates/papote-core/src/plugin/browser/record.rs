//! `browser.record_start` and `browser.record_stop`: a video of the owner's page, saved as a
//! `.webm` file in the workspace.
//!
//! The core checks the path's form here ([`check_relative`]); the host resolves it against the
//! workspace folder (`papote_plugin_host::workspace_target`) and hands the engine the absolute
//! file in its place, and names the file relative again in the answers. The engine films the
//! owner's page as one more viewer of its stream and encodes it.

use super::request::fields_of;
use super::save_path::check_relative;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::time::Duration;
use ts_rs::TS;

/// The extensions a recording's path may end in.
pub const RECORD_EXTENSIONS: &[&str] = &["webm"];
/// The longest a recording runs: at the cap it stops and saves itself.
pub const MAX_RECORDING: Duration = Duration::from_secs(5 * 60);

/// `browser.record_start`: where to save the video.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[ts(export, rename = "BrowserRecordStartParams")]
pub struct RecordStartParams {
    /// The file, a path relative to the workspace folder ending in `.webm`. As the plugin gives
    /// it, checked for its form ([`check_relative`]); the host replaces it with the absolute
    /// file it resolved before the engine sees it, and the engine creates the folders and writes
    /// it (into a `.part` file, copied at the end into a new `<name>.saving` that is renamed
    /// over the target).
    pub path: String,
}

/// `browser.record_start` answered: the recording runs.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename = "BrowserRecordStarted")]
pub struct RecordStarted {
    /// The file the video is saved to: relative to the workspace folder and `/`-separated in
    /// the plugin's answer.
    pub path: String,
}

/// What ended a recording.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename = "BrowserStoppedBy")]
pub enum StoppedBy {
    /// `browser.record_stop`.
    Request,
    /// It ran [`MAX_RECORDING`].
    Cap,
    /// The page closed (the conversation ended, the engine stopped, a crash).
    PageClosed,
}

/// `browser.record_stop` answered: the saved video.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename = "BrowserRecorded")]
pub struct Recorded {
    /// The saved file, relative to the workspace folder and `/`-separated in the plugin's
    /// answer.
    pub path: String,
    /// How long the video runs, in milliseconds.
    pub duration_ms: u32,
    /// The file's size.
    #[ts(type = "number")]
    pub bytes: u64,
    /// The page's frames drawn into the video.
    pub frames: u32,
    /// What ended it.
    pub stopped_by: StoppedBy,
}

pub(super) fn parse_record_start(fields: Map<String, Value>) -> Result<RecordStartParams, String> {
    let params: RecordStartParams = fields_of(fields)?;
    check_relative("path", &params.path, RECORD_EXTENSIONS)?;
    Ok(params)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::plugin::browser::{BROWSER_RECORD_START, BROWSER_RECORD_STOP, BrowserRequest};
    use serde_json::json;

    fn start(params: Value) -> Result<BrowserRequest, String> {
        BrowserRequest::parse(BROWSER_RECORD_START, &params).map_err(|e| e.to_string())
    }

    #[test]
    fn a_webm_path_in_the_workspace_is_taken() {
        let request = start(json!({ "path": "qa/runs/1/login.webm" })).expect("parses");
        assert_eq!(
            request,
            BrowserRequest::RecordStart(RecordStartParams {
                path: "qa/runs/1/login.webm".into()
            })
        );
        assert_eq!(request.method(), BROWSER_RECORD_START);
    }

    #[test]
    fn another_extension_an_escape_or_no_path_is_refused() {
        for path in [
            "a.mp4",
            "a.png",
            "a",
            "../a.webm",
            "/a.webm",
            "C:\\a.webm",
            "",
        ] {
            assert!(start(json!({ "path": path })).is_err(), "{path:?}");
        }
        assert!(start(json!({})).is_err());
        let unknown = start(json!({ "path": "a.webm", "fps": 30 })).unwrap_err();
        assert!(unknown.contains("fps"), "{unknown}");
    }

    #[test]
    fn record_stop_takes_no_params() {
        let stop = BrowserRequest::parse(BROWSER_RECORD_STOP, &json!({})).expect("parses");
        assert_eq!(stop, BrowserRequest::RecordStop);
        assert_eq!(stop.method(), BROWSER_RECORD_STOP);
        assert!(BrowserRequest::parse(BROWSER_RECORD_STOP, &json!({ "path": "a.webm" })).is_err());
    }

    #[test]
    fn the_answer_is_camel_case() {
        let recorded = Recorded {
            path: "a.webm".into(),
            duration_ms: 1500,
            bytes: 9,
            frames: 3,
            stopped_by: StoppedBy::PageClosed,
        };
        assert_eq!(
            serde_json::to_value(recorded).expect("json"),
            json!({ "path": "a.webm", "durationMs": 1500, "bytes": 9, "frames": 3,
                    "stoppedBy": "pageClosed" })
        );
    }
}
