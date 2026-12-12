//! What a page's events tell: its console messages, exceptions, failed requests and, for an
//! agent's page, the requests the origin rules blocked (piece 4); and the documents it loaded.

use crate::client::Event;
use papote_core::plugin::browser::{LogEntry, Logs, Problems};
use serde_json::Value;
use std::collections::{HashMap, HashSet, VecDeque};
use tokio::time::Instant;

/// The most log entries a page keeps; older ones are dropped and counted.
pub(crate) const MAX_ENTRIES: usize = 500;
/// The most requests a page remembers to name a failed one; the oldest is forgotten first.
const MAX_REQUESTS: usize = 2000;
/// The longest text of one log entry, in characters.
pub(crate) const MAX_ENTRY_TEXT: usize = 4000;
/// The longest address of one log entry, in characters: a page can make requests with
/// megabytes of query string.
pub(crate) const MAX_ENTRY_URL: usize = 2000;
/// The most documents a page remembers the status of; they are forgotten all at once past it.
const MAX_DOCUMENTS: usize = 256;

/// What a page's events tell, written by its event task.
#[derive(Debug)]
pub(crate) struct PageLog {
    started: Instant,
    entries: VecDeque<LogEntry>,
    dropped: u32,
    problems: Problems,
    /// Requests by id: the URL and method, to name one that fails.
    requests: HashMap<String, (String, String)>,
    request_order: VecDeque<String>,
    /// The documents answered, by loader id: their status and URL.
    documents: HashMap<String, (u16, String)>,
    /// The network ids of the requests the origin rules blocked: their failure is not counted
    /// again as a failed request.
    blocked: HashSet<String>,
    /// Why the last blocked request was refused, and its address.
    last_blocked: Option<(String, String)>,
}

impl PageLog {
    pub(crate) fn new() -> Self {
        Self {
            started: Instant::now(),
            entries: VecDeque::new(),
            dropped: 0,
            problems: Problems::default(),
            requests: HashMap::new(),
            request_order: VecDeque::new(),
            documents: HashMap::new(),
            blocked: HashSet::new(),
            last_blocked: None,
        }
    }

    /// Starts again, for a new `open`.
    pub(crate) fn reset(&mut self) {
        *self = Self::new();
    }

    pub(crate) fn problems(&self) -> Problems {
        self.problems
    }

    pub(crate) fn logs(&self) -> Logs {
        Logs {
            entries: self.entries.iter().cloned().collect(),
            dropped: self.dropped,
        }
    }

    /// The status of the document of `loader`, when it came over HTTP.
    pub(crate) fn document_status(&self, loader: &str) -> Option<u16> {
        self.documents.get(loader).map(|(status, _)| *status)
    }

    /// Records a request of the page the origin rules refused (`network`: its id in the
    /// Network domain, when known), before it fails.
    pub(crate) fn blocked(&mut self, url: &str, method: &str, reason: &str, network: Option<&str>) {
        if let Some(id) = network {
            if self.blocked.len() == MAX_REQUESTS {
                self.blocked.clear();
            }
            self.blocked.insert(id.to_owned());
        }
        self.problems.blocked_requests += 1;
        let url = cut_url(url);
        self.last_blocked = Some((url.clone(), cut(reason.to_owned())));
        let at_ms = self.at_ms();
        self.push(LogEntry::BlockedRequest {
            url,
            method: method.to_owned(),
            reason: cut(reason.to_owned()),
            at_ms,
        });
    }

    /// Records a JavaScript dialog the core answered ([`crate::dialog`]): a console line of
    /// level `dialog`, its message page content.
    pub(crate) fn dialog(&mut self, kind: &str, message: &str, how: &str) {
        let message = cut(prefix(message).to_owned());
        let at_ms = self.at_ms();
        self.push(LogEntry::Console {
            level: "dialog".into(),
            text: format!("{kind} {message:?}: {how}"),
            at_ms,
        });
    }

    /// The address and reason of the last request the rules blocked, if any since the `open`.
    pub(crate) fn last_blocked(&self) -> Option<&(String, String)> {
        self.last_blocked.as_ref()
    }

    fn at_ms(&self) -> u32 {
        u32::try_from(self.started.elapsed().as_millis()).unwrap_or(u32::MAX)
    }

    fn push(&mut self, entry: LogEntry) {
        if self.entries.len() == MAX_ENTRIES {
            self.entries.pop_front();
            self.dropped = self.dropped.saturating_add(1);
        }
        self.entries.push_back(entry);
    }

    /// Records what `event` tells; returns the loader id of a main-frame `load`.
    pub(crate) fn record(&mut self, event: &Event, main_frame: &str) -> Option<String> {
        let p = &event.params;
        let text = |ptr: &str| text_at(p, ptr);
        match event.method.as_str() {
            "Page.lifecycleEvent" => {
                if text("/name") == "load" && text("/frameId") == main_frame {
                    return Some(text("/loaderId").to_owned());
                }
            }
            "Runtime.consoleAPICalled" => self.console(p),
            "Runtime.exceptionThrown" => {
                self.problems.exceptions += 1;
                let at_ms = self.at_ms();
                self.push(LogEntry::Exception {
                    text: cut(exception_text(p)),
                    at_ms,
                });
            }
            "Network.requestWillBeSent" => self.request_sent(p),
            "Network.responseReceived" => self.response_received(p),
            "Network.loadingFailed" if self.blocked.contains(text("/requestId")) => {}
            "Network.loadingFailed" if p.get("canceled") != Some(&Value::Bool(true)) => {
                let (url, method) = self
                    .requests
                    .get(text("/requestId"))
                    .cloned()
                    .unwrap_or_default();
                self.failed(url, method, None, Some(text("/errorText").to_owned()));
            }
            _ => {}
        }
        None
    }

    /// `Runtime.consoleAPICalled`: a console line; an error or a failed assert is a problem.
    fn console(&mut self, p: &Value) {
        let level = text_at(p, "/type").to_owned();
        if level == "error" || level == "assert" {
            self.problems.console_errors += 1;
        }
        let args = p.get("args").and_then(Value::as_array);
        let text = args.map(|a| console_text(a)).unwrap_or_default();
        let at_ms = self.at_ms();
        self.push(LogEntry::Console {
            level,
            text: cut(text),
            at_ms,
        });
    }

    /// `Network.requestWillBeSent`: its URL and method kept, the oldest forgotten past the cap.
    fn request_sent(&mut self, p: &Value) {
        let id = text_at(p, "/requestId").to_owned();
        if self.request_order.len() == MAX_REQUESTS
            && let Some(old) = self.request_order.pop_front()
        {
            self.requests.remove(&old);
        }
        let request = (
            cut_url(text_at(p, "/request/url")),
            text_at(p, "/request/method").to_owned(),
        );
        self.request_order.push_back(id.clone());
        self.requests.insert(id, request);
    }

    /// `Network.responseReceived`: a document's status kept by its loader; 400 and up failed.
    fn response_received(&mut self, p: &Value) {
        let status = p
            .pointer("/response/status")
            .and_then(Value::as_f64)
            .map(|s| s as u16)
            .unwrap_or(0);
        let url = cut_url(text_at(p, "/response/url"));
        if text_at(p, "/type") == "Document" {
            if self.documents.len() >= MAX_DOCUMENTS {
                self.documents.clear();
            }
            self.documents
                .insert(text_at(p, "/loaderId").to_owned(), (status, url.clone()));
        }
        if status >= 400 {
            let method = self.method_of(text_at(p, "/requestId"));
            self.failed(url, method, Some(status), None);
        }
    }

    fn method_of(&self, request: &str) -> String {
        self.requests
            .get(request)
            .map(|(_, method)| method.clone())
            .unwrap_or_else(|| "GET".into())
    }

    fn failed(&mut self, url: String, method: String, status: Option<u16>, error: Option<String>) {
        self.problems.failed_requests += 1;
        let at_ms = self.at_ms();
        self.push(LogEntry::FailedRequest {
            url,
            method,
            status,
            error,
            at_ms,
        });
    }
}

/// A console call's arguments as text: strings as they are, other values as JSON or as the
/// browser describes them. Each is cut before it is copied, and the line stops growing past
/// [`MAX_ENTRY_TEXT`]: a page can log a string of hundreds of megabytes.
fn console_text(args: &[Value]) -> String {
    let one = |arg: &Value| match arg.get("value") {
        Some(Value::String(s)) => prefix(s).to_owned(),
        Some(other) => prefix(&other.to_string()).to_owned(),
        None => prefix(
            arg.get("unserializableValue")
                .or_else(|| arg.get("description"))
                .and_then(Value::as_str)
                .unwrap_or_default(),
        )
        .to_owned(),
    };
    let mut text = String::new();
    for (i, arg) in args.iter().enumerate() {
        if text.chars().count() > MAX_ENTRY_TEXT {
            break;
        }
        if i > 0 {
            text.push(' ');
        }
        text.push_str(&one(arg));
    }
    text
}

/// `text` up to one character past [`MAX_ENTRY_TEXT`], so [`cut`] still marks it cut.
fn prefix(text: &str) -> &str {
    match text.char_indices().nth(MAX_ENTRY_TEXT + 1) {
        Some((end, _)) => &text[..end],
        None => text,
    }
}

/// `url` cut at [`MAX_ENTRY_URL`] characters.
fn cut_url(url: &str) -> String {
    match url.char_indices().nth(MAX_ENTRY_URL) {
        Some((end, _)) => format!("{}…", &url[..end]),
        None => url.to_owned(),
    }
}

/// An exception's description (its message and stack), else CDP's text, and where.
fn exception_text(params: &Value) -> String {
    let details = params.get("exceptionDetails").unwrap_or(&Value::Null);
    let described = details
        .pointer("/exception/description")
        .and_then(Value::as_str);
    let text = details.get("text").and_then(Value::as_str).unwrap_or("");
    let mut out = described.unwrap_or(text).to_owned();
    if let Some(url) = details
        .get("url")
        .and_then(Value::as_str)
        .filter(|u| !u.is_empty())
    {
        let line = details
            .get("lineNumber")
            .and_then(Value::as_u64)
            .unwrap_or(0)
            + 1;
        out.push_str(&format!(" ({url}:{line})"));
    }
    out
}

fn cut(text: String) -> String {
    match text.char_indices().nth(MAX_ENTRY_TEXT) {
        Some((end, _)) => format!("{}…", &text[..end]),
        None => text,
    }
}

/// The string at `ptr` in `p`, or `""`.
fn text_at<'a>(p: &'a Value, ptr: &str) -> &'a str {
    p.pointer(ptr).and_then(Value::as_str).unwrap_or_default()
}
