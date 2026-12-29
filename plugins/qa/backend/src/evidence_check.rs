//! The rule on a new finding's evidence: what a screenshot or a video must be, and when a finding
//! of a visible problem is refused for lacking one.

use crate::model::str_of;
use crate::store::Store;
use serde_json::Value;

/// A log whose caption holds this (any case) says the browser could not save a screenshot.
const NO_SHOT: &str = "no screenshot";

fn is_media(e: &Value) -> bool {
    matches!(str_of(e, "kind"), "screenshot" | "video")
}

fn says_no_screenshot(e: &Value) -> bool {
    str_of(e, "kind") == "log" && str_of(e, "caption").to_lowercase().contains(NO_SHOT)
}

impl Store {
    /// Checks the `evidence` of a finding of kind `kind` in run `run_id`: each screenshot or video
    /// has a path of a file that exists in `runs/<run_id>/`. A `ui` finding needs one of them, or
    /// a `log` whose caption says no screenshot could be saved. Answers the warning to give a
    /// `bug` or `spec` finding with no screenshot, if any.
    pub(crate) fn check_finding_evidence(
        &self,
        kind: &str,
        run_id: &str,
        evidence: &[Value],
    ) -> Result<Option<String>, String> {
        let folder = format!("runs/{run_id}/");
        for e in evidence.iter().filter(|e| is_media(e)) {
            let Some(path) = e.get("path").and_then(Value::as_str) else {
                return Err(format!(
                    "A {} evidence needs a path: runs/{run_id}/<name>.{}.",
                    str_of(e, "kind"),
                    if str_of(e, "kind") == "video" {
                        "webm"
                    } else {
                        "png"
                    }
                ));
            };
            if !path.starts_with(&folder) {
                return Err(format!(
                    "The evidence path {path:?} is not in this run's folder: it must start with {folder}. Save it there with saveTo .papote/qa/{folder}<name>."
                ));
            }
            if !self.dir.join(path).is_file() {
                return Err(format!(
                    "The evidence file .papote/qa/{path} does not exist. Never invent a path: save the file first (browser.screenshot with saveTo .papote/qa/{path}), then pass the same path."
                ));
            }
        }
        if evidence.iter().any(says_no_screenshot) {
            return Ok(None);
        }
        let has_shot = evidence.iter().any(|e| str_of(e, "kind") == "screenshot");
        match kind {
            "ui" if !evidence.iter().any(is_media) => Err(format!(
                "A ui finding needs a screenshot or a video: take browser.screenshot with saveTo .papote/qa/{folder}<name>.png, highlight the faulty element, and pass it as evidence {{ kind: screenshot, path: {folder}<name>.png }}. Only when the browser cannot save files, give a log evidence whose caption says no screenshot could be saved."
            )),
            "bug" | "spec" if !has_shot => Ok(Some(format!(
                "The finding was added with no screenshot. Take one at the moment of the problem (browser.screenshot with saveTo .papote/qa/{folder}<name>.png) and pass it as evidence {{ kind: screenshot, path: {folder}<name>.png }}."
            ))),
            _ => Ok(None),
        }
    }
}
