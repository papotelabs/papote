//! The answers of the `browser.*` family. Every text in them that comes from the page (its
//! title, its text, a console message) is **page content**: the agent reads it, the loop never
//! obeys it (decision 3). From an agent's page, the text of `read` and the console and
//! exception messages of `logs` arrive marked untrusted ([`super::mark_untrusted`], piece 4).

use super::capture::{Audit, Screenshot};
use super::layout::Layout;
use super::record::{RecordStarted, Recorded};
use super::request::{ReadForm, Size};
use super::tabs::{AccessGranted, Released, TabInfo, TabList};
use crate::ids::ConversationId;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

/// One answer of the family, as the method gives it. Serialized as the inner answer alone.
#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[serde(untagged)]
#[ts(export)]
pub enum BrowserAnswer {
    /// `browser.status`.
    Status(BrowserStatus),
    /// `browser.open`.
    Opened(Opened),
    /// `browser.read`.
    Read(ReadAnswer),
    /// `browser.logs`.
    Logs(Logs),
    /// `browser.wait_for`.
    Waited(Waited),
    /// `browser.resize`.
    Resized(Resized),
    /// `browser.click`.
    Clicked(Clicked),
    /// `browser.type`.
    Typed(Typed),
    /// `browser.press`.
    Pressed(Pressed),
    /// `browser.wheel`.
    Wheeled(Wheeled),
    /// `browser.screenshot`.
    Screenshot(Screenshot),
    /// `browser.audit`.
    Audit(Audit),
    /// `browser.layout`.
    Layout(Layout),
    /// `browser.history` and `browser.navigate`.
    History(History),
    /// `browser.pages`.
    Pages(AgentPages),
    /// `browser.record_start`.
    RecordStarted(RecordStarted),
    /// `browser.record_stop`.
    Recorded(Recorded),
    /// `browser.tabs`, `tab_close`, `tab_activate`, `share` and `unshare`.
    Tabs(TabList),
    /// `browser.tab_new` and `tab_duplicate`.
    Tab(TabInfo),
    /// `browser.request_access`.
    Access(AccessGranted),
    /// `browser.release`.
    Released(Released),
}

/// `browser.status`: the family's version, the engine when one runs, and the owner's page.
/// Asking starts nothing.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct BrowserStatus {
    /// The family's version this core speaks ([`super::BROWSER_API`]).
    pub api: u32,
    /// The running engine; `null` when none runs (it starts on the first `open`).
    pub engine: Option<EngineState>,
    /// The owner's page; `null` when it has none open.
    pub page: Option<PageState>,
}

/// The running engine.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename = "BrowserEngine")]
pub struct EngineState {
    /// The browser chosen, by name (`Microsoft Edge`).
    pub browser: String,
    /// Its own name and version (`Edg/158.0.3540.6`).
    pub product: String,
    /// Whether it runs on a temporary profile, because another browser held Papote's shared
    /// one when it started: no site is signed in, and nothing is kept once it stops. The next
    /// engine tries the shared profile again.
    #[serde(default)]
    pub temporary_profile: bool,
}

/// An open page.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename = "BrowserPage")]
pub struct PageState {
    /// Its address now.
    pub url: String,
    /// Its title now (page content).
    pub title: String,
    /// Its size.
    pub size: Size,
}

/// What a page logged that is worth a look, counted since its last `open`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename = "BrowserProblems")]
pub struct Problems {
    /// `console.error` calls.
    pub console_errors: u32,
    /// Exceptions nobody caught.
    pub exceptions: u32,
    /// Requests that failed: no answer (refused, a bad name) or an HTTP status of 400 or more.
    /// A request the page cancelled is not one, nor one the origin rules blocked.
    pub failed_requests: u32,
    /// Requests of an agent's page the origin rules refused (piece 4): never sent.
    #[serde(default)]
    pub blocked_requests: u32,
}

/// `browser.open`: where the page ended up after redirects, how its document was answered,
/// its title and what went wrong while it loaded. `browser.logs` gives the details.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename = "BrowserOpened")]
pub struct Opened {
    /// The address after redirects.
    pub url: String,
    /// The HTTP status of the document; `null` when none came over HTTP (`about:`, `data:`).
    pub status: Option<u16>,
    /// The page's title (page content).
    pub title: String,
    /// The page's size.
    pub size: Size,
    /// What the page logged while it loaded.
    pub problems: Problems,
    /// What the reader must know about the engine the page runs on, in Papote's words (not
    /// page content): today, that it runs on a temporary profile, with no site signed in
    /// ([`EngineState::temporary_profile`]). Absent when there is nothing to say.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub notice: Option<String>,
}

/// `browser.read`: the page's address and title, then its content in the form asked.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename = "BrowserRead")]
pub struct ReadAnswer {
    /// The page's address now.
    pub url: String,
    /// Its title (page content).
    pub title: String,
    /// The form read.
    #[serde(rename = "as")]
    #[ts(rename = "as")]
    pub form: ReadForm,
    /// For `text`: the visible text; for `accessibility`: the tree, one node a line, indented
    /// two spaces a level, `role "name"` and its states. Empty for `scroll`. Page content.
    pub text: String,
    /// For `scroll`: every element that scrolls or could, the document's first. Empty
    /// otherwise.
    pub containers: Vec<ScrollContainer>,
    /// The text was cut at the limit.
    pub truncated: bool,
}

/// An element that scrolls, or could (its content overflows it), as `read` `as: "scroll"`
/// reports it: what a wheel or scroll bug needs.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename = "BrowserScrollContainer")]
pub struct ScrollContainer {
    /// A CSS selector that finds it (`html`, `#list`, `main > div:nth-of-type(2)`).
    pub selector: String,
    /// Its `scrollTop`, in CSS pixels.
    pub scroll_top: f64,
    /// Its `scrollLeft`.
    pub scroll_left: f64,
    /// Its `scrollHeight`.
    pub scroll_height: f64,
    /// Its `scrollWidth`.
    pub scroll_width: f64,
    /// Its `clientHeight`.
    pub client_height: f64,
    /// Its `clientWidth`.
    pub client_width: f64,
    /// Its computed `overflow-x`.
    pub overflow_x: String,
    /// Its computed `overflow-y`.
    pub overflow_y: String,
    /// Its computed `overscroll-behavior`.
    pub overscroll_behavior: String,
}

/// `browser.logs`: what the page logged since its last `open`, oldest first.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename = "BrowserLogs")]
pub struct Logs {
    /// The entries kept, oldest first.
    pub entries: Vec<LogEntry>,
    /// How many older entries were dropped past the limit the page keeps.
    pub dropped: u32,
}

/// One entry of [`Logs`]. `atMs` counts from the start of the page's last `open`. Its texts are
/// page content.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
#[ts(export, rename = "BrowserLogEntry")]
pub enum LogEntry {
    /// A `console` call: `level` is `error`, `warning`, `log`, `info`, `debug`, … as CDP names
    /// it.
    Console {
        /// The call's level.
        level: String,
        /// Its arguments, as text, space-separated.
        text: String,
        /// When, in ms.
        at_ms: u32,
    },
    /// An exception nobody caught.
    Exception {
        /// Its message and where it was thrown.
        text: String,
        /// When, in ms.
        at_ms: u32,
    },
    /// A request that got no answer, or an HTTP status of 400 or more.
    FailedRequest {
        /// The address asked.
        url: String,
        /// `GET`, `POST`, …
        method: String,
        /// The status, when there was an answer.
        status: Option<u16>,
        /// Why it got none (`net::ERR_CONNECTION_REFUSED`), when it got none.
        error: Option<String>,
        /// When, in ms.
        at_ms: u32,
    },
    /// A request of an agent's page the origin rules refused: it was never sent (piece 4).
    BlockedRequest {
        /// The address asked.
        url: String,
        /// `GET`, `POST`, …
        method: String,
        /// Why the rules refused it.
        reason: String,
        /// When, in ms.
        at_ms: u32,
    },
}

/// `browser.wait_for`: found, after this long. Not found in time is a failure.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename = "BrowserWaited")]
pub struct Waited {
    /// How long it took, in ms.
    pub waited_ms: u32,
}

/// `browser.resize`: the size now.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename = "BrowserResized")]
pub struct Resized {
    /// The page's size, kept for the owner's later pages.
    pub size: Size,
}

/// `browser.history` and `browser.navigate`: where the page is in its history, read from the
/// browser's own list of entries (CDP's `Page.getNavigationHistory`), so it answers while a
/// document loads.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename = "BrowserHistory")]
pub struct History {
    /// The current entry's address.
    pub url: String,
    /// The current entry's title (page content).
    pub title: String,
    /// Whether an entry is before the current one.
    pub can_go_back: bool,
    /// Whether an entry is after the current one.
    pub can_go_forward: bool,
}

/// `browser.pages`: the agents' pages open now, for the person's Browser tab (piece 13). The
/// host keeps only the conversations of the asking plugin's workspace.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename = "BrowserAgentPages")]
pub struct AgentPages {
    /// One per conversation with an open page, by conversation id.
    pub pages: Vec<AgentPage>,
}

/// One agent's open page.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename = "BrowserAgentPage")]
pub struct AgentPage {
    /// The conversation whose page it is.
    pub conversation: ConversationId,
    /// Its address now.
    pub url: String,
    /// Its title now (page content).
    pub title: String,
}

/// A point of the window, in CSS pixels from its top-left corner: where input was sent.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, TS)]
#[ts(export, rename = "BrowserPoint")]
pub struct Point {
    /// From the left edge.
    pub x: f64,
    /// From the top edge.
    pub y: f64,
}

/// `browser.click`: what was clicked, where, and what followed. The element is scrolled into
/// view and must be visible, still and uncovered first.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename = "BrowserClicked")]
pub struct Clicked {
    /// The element, described: its tag, id or first class, and the start of its text (page
    /// content).
    pub clicked: String,
    /// Where the click was sent: the centre of the element's box.
    pub at: Point,
    /// Whether the page navigated (a new document, or a move within it) after the click.
    pub navigated: bool,
    /// The page's address after the click.
    pub url: String,
    /// Its title after the click (page content).
    pub title: String,
    /// What the click added to the log; `browser.logs` gives the details.
    pub problems: Problems,
}

/// `browser.type`: the field typed into. The text is never echoed back.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename = "BrowserTyped")]
pub struct Typed {
    /// The field, described (page content).
    pub typed: String,
    /// How many characters were typed.
    pub length: u32,
    /// Whether the field was emptied first.
    pub cleared: bool,
    /// Whether Enter was pressed after the text.
    pub submitted: bool,
    /// What typing added to the log.
    pub problems: Problems,
}

/// `browser.press`: the key as the page got it, where it went and how long it was held.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename = "BrowserPressed")]
pub struct Pressed {
    /// `KeyboardEvent.key` as sent (`a`, `A` with Shift, `Enter`).
    pub key: String,
    /// `KeyboardEvent.code` as sent (`KeyA`, `Enter`).
    pub code: String,
    /// Where the key events went: the focused element, described, or `the page (body)` (page
    /// content).
    pub to: String,
    /// How long the key was down, measured, in ms.
    pub held_ms: u32,
    /// The page's address after the press.
    pub url: String,
    /// What the press added to the log.
    pub problems: Problems,
}

/// `browser.wheel`: where the events went and what scrolled.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename = "BrowserWheeled")]
pub struct Wheeled {
    /// The point the events were sent at.
    pub at: Point,
    /// The element under that point, described (page content): when it is not the one named,
    /// something covers it.
    pub over: String,
    /// Every scroll container whose offset changed over the call, the document's first, as
    /// `read` `as: "scroll"` names them. Empty when nothing scrolled.
    pub scrolled: Vec<Scrolled>,
    /// The page's address after the wheel.
    pub url: String,
    /// What the wheel added to the log.
    pub problems: Problems,
}

/// One scroll container that moved during `wheel`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename = "BrowserScrolled")]
pub struct Scrolled {
    /// A CSS selector that finds it (`html`, `#list`).
    pub selector: String,
    /// Its offsets before the first event.
    pub before: ScrollOffset,
    /// Its offsets once the last one settled.
    pub after: ScrollOffset,
}

/// A scroll container's offsets, in CSS pixels.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename = "BrowserScrollOffset")]
pub struct ScrollOffset {
    /// Its `scrollTop`.
    pub top: f64,
    /// Its `scrollLeft`.
    pub left: f64,
}
