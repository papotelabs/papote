//! Whether a page's main frame shows the engine's own error page ("can't reach this page"), and
//! with which code: a tab's `loadError`, so the person's view draws its own error over it.
//!
//! The engine commits its error page as a document of the main frame, and `Page.frameNavigated`
//! then carries `frame.unreachableUrl`; a document that loaded lacks it. That commit is the
//! only thing that sets or clears the error, so an `open`, a link, Back, Forward and Reload are
//! all read alike, and a navigation that never commits (cancelled, or refused before it
//! starts) leaves the page as it was. The code is the `errorText` of the main document's
//! `Network.loadingFailed`, which comes before the commit.
//!
//! The same main-document requests tell where a navigation under way goes (a tab's
//! `loadingUrl`): the last one's address, a redirect's included, until the frame stops loading.

use crate::client::Event;
use serde_json::Value;

/// The code given when the error page committed and its request's failure was not seen.
const UNKNOWN: &str = "net::ERR_FAILED";
/// The code of a cancelled navigation: it shows no error page.
const ABORTED: &str = "net::ERR_ABORTED";

/// One page's load error, written by its event task.
#[derive(Debug, Default)]
pub(crate) struct LoadError {
    /// The id of the main frame's last document request.
    request: Option<String>,
    /// Why that request failed, until the main frame commits a document.
    failed: Option<String>,
    /// The code of the error page the main frame shows.
    shown: Option<String>,
    /// The address of the main frame's last document request, until its loading stops.
    loading: Option<String>,
}

impl LoadError {
    /// The address the main frame's navigation under way goes to; `None` once it stopped
    /// loading, or before the engine asked for its document (a page from the back-forward cache
    /// asks for none).
    pub(crate) fn loading_url(&self) -> Option<String> {
        self.loading.clone()
    }

    /// The engine's code (`net::ERR_CONNECTION_REFUSED`) while the main frame shows the engine's
    /// error page; `None` for any other document.
    pub(crate) fn shown(&self) -> Option<String> {
        self.shown.clone()
    }

    /// Records what `event` tells of the main frame `main_frame`. Requests of other frames and
    /// sub-resources are not the page's document: they never count.
    pub(crate) fn record(&mut self, event: &Event, main_frame: &str) {
        let p = &event.params;
        let text = |ptr: &str| p.pointer(ptr).and_then(Value::as_str);
        match event.method.as_str() {
            "Network.requestWillBeSent"
                if text("/type") == Some("Document") && text("/frameId") == Some(main_frame) =>
            {
                self.request = text("/requestId").map(str::to_owned);
                self.failed = None;
                self.loading = text("/request/url").map(str::to_owned);
            }
            "Page.frameStoppedLoading" if text("/frameId") == Some(main_frame) => {
                self.loading = None;
            }
            "Network.loadingFailed"
                if self.request.is_some() && text("/requestId") == self.request.as_deref() =>
            {
                let canceled = p.get("canceled") == Some(&Value::Bool(true));
                self.failed = text("/errorText")
                    .filter(|code| !canceled && !code.is_empty() && *code != ABORTED)
                    .map(str::to_owned);
            }
            "Page.frameNavigated"
                if text("/frame/id") == Some(main_frame)
                    && p.pointer("/frame/parentId").is_none() =>
            {
                let failed = self.failed.take();
                self.shown = text("/frame/unreachableUrl")
                    .map(|_| failed.unwrap_or_else(|| UNKNOWN.to_owned()));
            }
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    const REFUSED: &str = "net::ERR_CONNECTION_REFUSED";

    fn after(events: &[(&str, Value)]) -> Option<String> {
        let mut error = LoadError::default();
        for (method, params) in events {
            let event = Event {
                method: (*method).into(),
                params: params.clone(),
            };
            error.record(&event, "F");
        }
        error.shown()
    }

    fn sent(request: &str, frame: &str, kind: &str) -> (&'static str, Value) {
        let params = json!({ "requestId": request, "frameId": frame, "type": kind });
        ("Network.requestWillBeSent", params)
    }

    fn failed(request: &str, code: &str) -> (&'static str, Value) {
        let params =
            json!({ "requestId": request, "errorText": code, "canceled": code == ABORTED });
        ("Network.loadingFailed", params)
    }

    fn committed(frame: Value) -> (&'static str, Value) {
        ("Page.frameNavigated", json!({ "frame": frame }))
    }

    fn error_page() -> (&'static str, Value) {
        committed(json!({ "id": "F", "url": "chrome-error://chromewebdata/",
            "unreachableUrl": "http://down.test/" }))
    }

    #[test]
    fn a_refused_document_sets_the_code_and_a_document_that_loads_clears_it() {
        let refused = [
            sent("1", "F", "Document"),
            failed("1", REFUSED),
            error_page(),
        ];
        assert_eq!(after(&refused).as_deref(), Some(REFUSED));
        let mut then_loaded = refused.to_vec();
        then_loaded.push(sent("2", "F", "Document"));
        then_loaded.push(committed(json!({ "id": "F", "url": "http://up.test/" })));
        assert_eq!(after(&then_loaded), None);
        // An error page whose request's failure was not seen still says the page failed.
        assert_eq!(after(&[error_page()]).as_deref(), Some(UNKNOWN));
    }

    #[test]
    fn a_subresource_a_subframe_or_a_cancelled_navigation_never_sets_it() {
        let page = committed(json!({ "id": "F", "url": "http://up.test/" }));
        let subresource = [sent("1", "F", "Image"), failed("1", REFUSED), page.clone()];
        assert_eq!(after(&subresource), None);
        let subframe = [
            sent("1", "CHILD", "Document"),
            failed("1", REFUSED),
            committed(json!({ "id": "CHILD", "parentId": "F", "unreachableUrl": "http://x/" })),
        ];
        assert_eq!(after(&subframe), None);
        // Cancelled: nothing commits, and the error page already shown keeps its own code.
        let aborted = [sent("1", "F", "Document"), failed("1", ABORTED)];
        assert_eq!(after(&aborted), None);
        let kept = [
            sent("1", "F", "Document"),
            failed("1", REFUSED),
            error_page(),
            sent("2", "F", "Document"),
            failed("2", ABORTED),
        ];
        assert_eq!(after(&kept).as_deref(), Some(REFUSED));
        // A cancelled request's code is not the next error page's.
        let mixed = [
            sent("1", "F", "Document"),
            failed("1", ABORTED),
            error_page(),
        ];
        assert_eq!(after(&mixed).as_deref(), Some(UNKNOWN));
    }

    fn loading_after(events: &[(&str, Value)]) -> Option<String> {
        let mut error = LoadError::default();
        for (method, params) in events {
            let event = Event {
                method: (*method).into(),
                params: params.clone(),
            };
            error.record(&event, "F");
        }
        error.loading_url()
    }

    fn asked(request: &str, frame: &str, kind: &str, url: &str) -> (&'static str, Value) {
        let params = json!({ "requestId": request, "frameId": frame, "type": kind,
            "request": { "url": url } });
        ("Network.requestWillBeSent", params)
    }

    fn stopped(frame: &str) -> (&'static str, Value) {
        ("Page.frameStoppedLoading", json!({ "frameId": frame }))
    }

    #[test]
    fn the_loading_address_is_the_main_documents_last_redirect_until_it_stops() {
        let first = asked("1", "F", "Document", "http://a.test/");
        assert_eq!(
            loading_after(std::slice::from_ref(&first)).as_deref(),
            Some("http://a.test/")
        );
        // A redirect is sent again under the same request, to its new address.
        let redirected = [
            first.clone(),
            asked("1", "F", "Document", "https://b.test/"),
        ];
        assert_eq!(
            loading_after(&redirected).as_deref(),
            Some("https://b.test/")
        );
        // A sub-resource, a sub-frame's document and another frame's stop change nothing.
        let others = [
            first.clone(),
            asked("2", "F", "Image", "http://a.test/i.png"),
            asked("3", "CHILD", "Document", "http://ads.test/"),
            stopped("CHILD"),
        ];
        assert_eq!(loading_after(&others).as_deref(), Some("http://a.test/"));
        assert_eq!(loading_after(&[first, stopped("F")]), None);
    }
}
