//! What a page's events tell: its console messages, exceptions, failed requests and, for an
//! agent's page, the requests the origin rules blocked (piece 4); and the documents it loaded.
//!
//! Each entry is kept with the site of the document it came from ([`crate::page_log_site`]):
//! the person and an agent's own page read the whole log, a tab shared with an agent for one
//! site that site's entries and counts alone ([`PageLog::logs_in`], [`PageLog::problems_in`]).

use crate::client::Event;
use crate::page_log_site::{Counts, Sites};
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
    /// The entries, each with the site it came from (`None`: tied to none).
    entries: VecDeque<(Option<String>, LogEntry)>,
    dropped: u32,
    problems: Problems,
    /// Requests by id: the URL, the method and the site, to name one that fails.
    requests: HashMap<String, (String, String, Option<String>)>,
    request_order: VecDeque<String>,
    /// The documents answered, by loader id: their status and URL.
    documents: HashMap<String, (u16, String)>,
    /// The network ids of the requests the origin rules blocked: their failure is not counted
    /// again as a failed request.
    blocked: HashSet<String>,
    /// Why the last blocked request was refused, and its address.
    last_blocked: Option<(String, String)>,
    /// The site of each document, frame and context of the page, and each site's counts.
    sites: Sites,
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
            sites: Sites::default(),
        }
    }

    /// Starts again, for a new `open`: its entries and counts, the page's and each site's, and
    /// the last blocked request. What ties the page's documents, frames, contexts and requests
    /// to their sites is kept: an `open` that loads no new document (a `#fragment` of the one
    /// shown) is told of no new commit nor context, and what that document logs after it is
    /// still its site's.
    pub(crate) fn reset(&mut self) {
        let fresh = Self::new();
        self.started = fresh.started;
        self.entries = fresh.entries;
        self.dropped = fresh.dropped;
        self.problems = fresh.problems;
        self.last_blocked = fresh.last_blocked;
        self.sites.clear_counts();
    }

    pub(crate) fn logs(&self) -> Logs {
        Logs {
            entries: self.entries.iter().map(|(_, e)| e.clone()).collect(),
            dropped: self.dropped,
        }
    }

    /// The log as a reader on `site` sees it: the whole log for `None` (the person, an agent's
    /// own page); for a tab shared for `site`, that site's entries, and how many of them were
    /// dropped.
    pub(crate) fn logs_in(&self, site: Option<&str>) -> Logs {
        let Some(site) = site else {
            return self.logs();
        };
        Logs {
            entries: self
                .entries
                .iter()
                .filter(|(of, _)| of.as_deref() == Some(site))
                .map(|(_, e)| e.clone())
                .collect(),
            dropped: self.sites.counts(site).dropped,
        }
    }

    /// The problems as [`PageLog::logs_in`] reads them: the page's, or `site`'s alone.
    pub(crate) fn problems_in(&self, site: Option<&str>) -> Problems {
        match site {
            None => self.problems,
            Some(site) => self.sites.counts(site).problems,
        }
    }

    /// The status of the document of `loader`, when it came over HTTP.
    pub(crate) fn document_status(&self, loader: &str) -> Option<u16> {
        self.documents.get(loader).map(|(status, _)| *status)
    }

    /// Records a request of the page the origin rules refused (`network`: its id in the
    /// Network domain, when known), before it fails. Tied to no site: only an agent's own page
    /// is guarded, and it reads its whole log.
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
        self.push(
            None,
            LogEntry::BlockedRequest {
                url,
                method: method.to_owned(),
                reason: cut(reason.to_owned()),
                at_ms,
            },
        );
    }

    /// Records a JavaScript dialog the core answered ([`crate::dialog`]) of the document at
    /// `url`: a console line of level `dialog`, its message page content.
    pub(crate) fn dialog(&mut self, kind: &str, message: &str, how: &str, url: &str) {
        let message = cut(prefix(message).to_owned());
        let at_ms = self.at_ms();
        let site = self.sites.of_dialog(url);
        self.push(
            site,
            LogEntry::Console {
                level: "dialog".into(),
                text: format!("{kind} {message:?}: {how}"),
                at_ms,
            },
        );
    }

    /// The address and reason of the last request the rules blocked, if any since the `open`.
    pub(crate) fn last_blocked(&self) -> Option<&(String, String)> {
        self.last_blocked.as_ref()
    }

    fn at_ms(&self) -> u32 {
        u32::try_from(self.started.elapsed().as_millis()).unwrap_or(u32::MAX)
    }

    /// Keeps `entry` of `site`; the oldest entry dropped past the cap is counted for the page
    /// and for its own site.
    fn push(&mut self, site: Option<String>, entry: LogEntry) {
        if self.entries.len() == MAX_ENTRIES
            && let Some((old, _)) = self.entries.pop_front()
        {
            self.dropped = self.dropped.saturating_add(1);
            let dropped = |c: &mut Counts| c.dropped = c.dropped.saturating_add(1);
            self.sites.count(old.as_deref(), dropped);
        }
        self.entries.push_back((site, entry));
    }

    /// Counts a problem with `add`, for the page and for `site`.
    fn problem(&mut self, site: Option<&str>, add: fn(&mut Problems)) {
        add(&mut self.problems);
        self.sites.count(site, |c| add(&mut c.problems));
    }

    /// Records what `event` tells; returns the loader id of a main-frame `load`.
    pub(crate) fn record(&mut self, event: &Event, main_frame: &str) -> Option<String> {
        self.sites.observe(event, main_frame);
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
                let context = p.pointer("/exceptionDetails/executionContextId");
                let site = self.sites.of_context(context.and_then(Value::as_i64));
                self.problem(site.as_deref(), |p| p.exceptions += 1);
                let at_ms = self.at_ms();
                let text = cut(exception_text(p));
                self.push(site, LogEntry::Exception { text, at_ms });
            }
            "Network.requestWillBeSent" => self.request_sent(p, main_frame),
            "Network.responseReceived" => self.response_received(p, main_frame),
            "Network.loadingFailed" if self.blocked.contains(text("/requestId")) => {}
            "Network.loadingFailed" if p.get("canceled") != Some(&Value::Bool(true)) => {
                let (url, method, site) = self
                    .requests
                    .get(text("/requestId"))
                    .cloned()
                    .unwrap_or_default();
                let error = Some(text("/errorText").to_owned());
                self.failed(site, url, method, None, error);
            }
            _ => {}
        }
        None
    }

    /// `Runtime.consoleAPICalled`: a console line; an error or a failed assert is a problem.
    fn console(&mut self, p: &Value) {
        let context = p.get("executionContextId").and_then(Value::as_i64);
        let site = self.sites.of_context(context);
        let level = text_at(p, "/type").to_owned();
        if level == "error" || level == "assert" {
            self.problem(site.as_deref(), |p| p.console_errors += 1);
        }
        let args = p.get("args").and_then(Value::as_array);
        let text = args.map(|a| console_text(a)).unwrap_or_default();
        let at_ms = self.at_ms();
        self.push(
            site,
            LogEntry::Console {
                level,
                text: cut(text),
                at_ms,
            },
        );
    }

    /// `Network.requestWillBeSent`: its URL, method and site kept, the oldest forgotten past
    /// the cap. A redirect's next hop replaces them.
    fn request_sent(&mut self, p: &Value, main_frame: &str) {
        let id = text_at(p, "/requestId").to_owned();
        if self.request_order.len() == MAX_REQUESTS
            && let Some(old) = self.request_order.pop_front()
        {
            self.requests.remove(&old);
        }
        let url = text_at(p, "/request/url");
        let request = (
            cut_url(url),
            text_at(p, "/request/method").to_owned(),
            self.sites.of_request(p, url, main_frame),
        );
        self.request_order.push_back(id.clone());
        self.requests.insert(id, request);
    }

    /// `Network.responseReceived`: a document's status kept by its loader; 400 and up failed.
    fn response_received(&mut self, p: &Value, main_frame: &str) {
        let status = p
            .pointer("/response/status")
            .and_then(Value::as_f64)
            .map(|s| s as u16)
            .unwrap_or(0);
        let address = text_at(p, "/response/url");
        let url = cut_url(address);
        if text_at(p, "/type") == "Document" {
            if self.documents.len() >= MAX_DOCUMENTS {
                self.documents.clear();
            }
            self.documents
                .insert(text_at(p, "/loaderId").to_owned(), (status, url.clone()));
        }
        if status >= 400 {
            let (method, site) = match self.requests.get(text_at(p, "/requestId")) {
                Some((_, method, site)) => (method.clone(), site.clone()),
                None => ("GET".into(), self.sites.of_request(p, address, main_frame)),
            };
            self.failed(site, url, method, Some(status), None);
        }
    }

    fn failed(
        &mut self,
        site: Option<String>,
        url: String,
        method: String,
        status: Option<u16>,
        error: Option<String>,
    ) {
        self.problem(site.as_deref(), |p| p.failed_requests += 1);
        let at_ms = self.at_ms();
        let entry = LogEntry::FailedRequest {
            url,
            method,
            status,
            error,
            at_ms,
        };
        self.push(site, entry);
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
