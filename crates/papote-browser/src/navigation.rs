//! The main frame's navigations as a page's events tell them ([`crate::page`]).

use crate::client::Event;
use serde_json::Value;

/// The main frame's navigations, as its events tell: how many started (a new document, or a
/// move within the document), and whether a document is loading. `click` reads it to tell
/// whether it navigated.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct Navigation {
    pub(crate) count: u64,
    pub(crate) loading: bool,
}

impl Navigation {
    /// The state after `event`, for the main frame `main_frame`.
    pub(crate) fn after(mut self, event: &Event, main_frame: &str) -> Self {
        let frame = event.params.get("frameId").and_then(Value::as_str);
        if frame != Some(main_frame) {
            return self;
        }
        match event.method.as_str() {
            "Page.frameStartedLoading" => {
                self.count += 1;
                self.loading = true;
            }
            "Page.frameStoppedLoading" => self.loading = false,
            "Page.navigatedWithinDocument" => self.count += 1,
            _ => {}
        }
        self
    }
}
