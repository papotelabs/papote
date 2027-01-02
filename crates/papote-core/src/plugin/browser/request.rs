//! The parameters of the `browser.*` family, parsed and checked before the engine sees them.
//!
//! Every request's params are a JSON object holding an optional `"v"` (the family's version,
//! [`BROWSER_API`]) and the method's own fields below. Unknown fields are refused, so a plugin
//! built for a later version learns it at once. Whose page it is ([`super::PageOwner`]) is not
//! in the params: the host sets it from the call the plugin serves (decision 14).

use super::capture::{self, AuditParams, ScreenshotParams};
use super::input::{self, ClickParams, PressParams, TypeParams, WheelParams};
use super::layout::{LayoutParams, parse_layout};
use super::{
    BROWSER_API, BROWSER_AUDIT, BROWSER_CLICK, BROWSER_HISTORY, BROWSER_LAYOUT, BROWSER_LOGS,
    BROWSER_NAVIGATE, BROWSER_OPEN, BROWSER_PAGES, BROWSER_PRESS, BROWSER_READ,
    BROWSER_RECORD_START, BROWSER_RECORD_STOP, BROWSER_RELEASE, BROWSER_REQUEST_ACCESS,
    BROWSER_RESIZE, BROWSER_SCREENSHOT, BROWSER_SHARE, BROWSER_STATUS, BROWSER_TAB_ACTIVATE,
    BROWSER_TAB_CLOSE, BROWSER_TAB_DUPLICATE, BROWSER_TAB_NEW, BROWSER_TABS, BROWSER_TYPE,
    BROWSER_UNSHARE, BROWSER_WAIT_FOR, BROWSER_WHEEL, BrowserFailure, RecordStartParams,
    ReleaseParams, RequestAccessParams, ShareParams, TabNewParams, TabParams, UnshareParams,
    record, tabs,
};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::collections::BTreeMap;
use ts_rs::TS;

/// A page's width when none was given: 1280, the plugin's `viewportWidth` default.
pub const DEFAULT_WIDTH: u32 = 1280;
/// A page's height when none was given: 800, the plugin's `viewportHeight` default.
pub const DEFAULT_HEIGHT: u32 = 800;
/// The longest URL `open` takes, in characters.
pub const MAX_URL: usize = 8192;
/// The most `localStorage` entries `open` writes.
pub const MAX_LOCAL_STORAGE: usize = 100;
/// The most bytes of `localStorage` keys and values together: browsers hold about 5 MB a
/// origin; a megabyte is far more than a test needs and keeps the script small.
const MAX_LOCAL_STORAGE_BYTES: usize = 1 << 20;
/// How long `open` waits for the page's `load` when no `timeoutMs` is given.
pub const DEFAULT_OPEN_TIMEOUT_MS: u32 = 30_000;
/// The longest `open` may wait for `load`: well under a tool call's own limit
/// ([`crate::plugin::sandbox::TOOL_CALL_MS`]), so a slow page ends as the open's own timeout,
/// with its words, and not as the runner's, which restarts the plugin. The margin covers the
/// engine's start and what the open does after `load`.
pub const MAX_OPEN_TIMEOUT_MS: u32 = 90_000;
const _: () = assert!(MAX_OPEN_TIMEOUT_MS as u64 + 20_000 <= crate::plugin::sandbox::TOOL_CALL_MS);
/// How long `wait_for` waits when no `timeoutMs` is given.
pub const DEFAULT_WAIT_MS: u32 = 10_000;
/// The longest `wait_for` may wait.
pub const MAX_WAIT_MS: u32 = 60_000;
/// The longest CSS selector or text to wait for, in characters.
const MAX_QUERY: usize = 1024;
/// Width bounds: the plugin's `viewportWidth` setting's.
pub(super) const WIDTHS: std::ops::RangeInclusive<u32> = 320..=3840;
/// Height bounds: the plugin's `viewportHeight` setting's.
pub(super) const HEIGHTS: std::ops::RangeInclusive<u32> = 240..=2160;

/// A page's size in CSS pixels. Kept per owner: a size given to `open` or `resize` holds for
/// the owner's later pages (the size is kept for the conversation).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export, rename = "BrowserSize")]
pub struct Size {
    /// In CSS pixels, 320 to 3840.
    pub width: u32,
    /// In CSS pixels, 240 to 2160.
    pub height: u32,
}

impl Default for Size {
    fn default() -> Self {
        Self {
            width: DEFAULT_WIDTH,
            height: DEFAULT_HEIGHT,
        }
    }
}

/// `browser.open`: the URL, an optional size, `localStorage` values written before the page's
/// own scripts run, and how long to wait for its `load`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[ts(export, rename = "BrowserOpenParams")]
pub struct OpenParams {
    /// The address to open. For an agent's page, the origin rules apply: a host they would
    /// ask about holds the call for the person, a private one is refused.
    pub url: String,
    /// The page's width; absent keeps the owner's (1280 at first).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub width: Option<u32>,
    /// The page's height; absent keeps the owner's (800 at first).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub height: Option<u32>,
    /// Written into the `localStorage` of the document the URL loads (after redirects) before
    /// any of its scripts run, so a page reads them on its first start.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    #[ts(as = "Option<BTreeMap<String, String>>", optional)]
    pub local_storage: BTreeMap<String, String>,
    /// How long to wait for the page's `load`, in ms (default 30 000, at most 90 000, under the
    /// tool call's 120 s).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub timeout_ms: Option<u32>,
}

impl OpenParams {
    /// An open of `url` with everything else left to its defaults.
    pub fn to(url: impl Into<String>) -> Self {
        Self {
            url: url.into(),
            width: None,
            height: None,
            local_storage: BTreeMap::new(),
            timeout_ms: None,
        }
    }

    /// The wait for `load`, its default filled in.
    pub fn timeout_ms(&self) -> u32 {
        self.timeout_ms.unwrap_or(DEFAULT_OPEN_TIMEOUT_MS)
    }
}

/// What `browser.read` gives.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename = "BrowserReadForm")]
pub enum ReadForm {
    /// The page's visible text (`innerText`), or one element's.
    #[default]
    Text,
    /// The accessibility tree, as a screen reader gets it: one line per node, role and name.
    Accessibility,
    /// The scroll containers, with their offsets, sizes, `overflow` and
    /// `overscroll-behavior`.
    Scroll,
}

/// `browser.read`.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[ts(export, rename = "BrowserReadParams")]
pub struct ReadParams {
    /// The form; `text` when absent.
    #[serde(default, rename = "as")]
    #[ts(as = "Option<ReadForm>", optional, rename = "as")]
    pub form: ReadForm,
    /// For `text` only: the element (a CSS selector) whose text to read; the whole page when
    /// absent.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub selector: Option<String>,
}

/// `browser.logs`: no fields yet. What was logged since the page's last `open`.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize, TS)]
#[serde(deny_unknown_fields)]
#[ts(export, rename = "BrowserLogsParams")]
pub struct LogsParams {}

/// The params of a method that takes none (`browser.status`, `browser.history`): any field is
/// refused, so a caller that thinks it passes one learns it does not. Not a wire type: those
/// request variants carry nothing.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct NoParams {}

/// What `browser.wait_for` waits for.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename = "BrowserWaitTarget")]
pub enum WaitTarget {
    /// Text appearing in the page's visible text.
    Text(String),
    /// An element matching a CSS selector.
    Selector(String),
}

/// `browser.wait_for`: exactly one of `text` and `selector`, and how long to wait.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename = "BrowserWaitForParams")]
pub struct WaitForParams {
    /// `{ "text": … }` or `{ "selector": … }`, beside `timeoutMs`.
    #[serde(flatten)]
    #[ts(flatten)]
    pub target: WaitTarget,
    /// In ms (default 10 000, at most 60 000).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub timeout_ms: Option<u32>,
}

impl WaitForParams {
    /// The wait, its default filled in.
    pub fn timeout_ms(&self) -> u32 {
        self.timeout_ms.unwrap_or(DEFAULT_WAIT_MS)
    }
}

/// `browser.resize`: the new size, kept for the owner's later pages. The page is not reloaded.
pub type ResizeParams = Size;

/// What `browser.navigate` does to the page.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename = "BrowserNavigateAction")]
pub enum NavigateAction {
    /// To the entry before the current one; nothing when there is none.
    Back,
    /// To the entry after the current one; nothing when there is none.
    Forward,
    /// Loads the current document again.
    Reload,
    /// Stops loading.
    Stop,
}

/// `browser.navigate`: one move in the page's history, or a reload or stop. Answered once the
/// browser took it, without waiting for the document's `load`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(deny_unknown_fields)]
#[ts(export, rename = "BrowserNavigateParams")]
pub struct NavigateParams {
    /// What to do.
    pub action: NavigateAction,
}

/// One request of the family, checked.
#[derive(Debug, Clone, PartialEq)]
pub enum BrowserRequest {
    /// [`BROWSER_STATUS`].
    Status,
    /// [`BROWSER_OPEN`].
    Open(OpenParams),
    /// [`BROWSER_READ`].
    Read(ReadParams),
    /// [`BROWSER_LOGS`].
    Logs(LogsParams),
    /// [`BROWSER_WAIT_FOR`].
    WaitFor(WaitForParams),
    /// [`BROWSER_RESIZE`].
    Resize(ResizeParams),
    /// [`BROWSER_CLICK`].
    Click(ClickParams),
    /// [`BROWSER_TYPE`].
    Type(TypeParams),
    /// [`BROWSER_PRESS`].
    Press(PressParams),
    /// [`BROWSER_WHEEL`].
    Wheel(WheelParams),
    /// [`BROWSER_SCREENSHOT`].
    Screenshot(ScreenshotParams),
    /// [`BROWSER_AUDIT`].
    Audit(AuditParams),
    /// [`BROWSER_LAYOUT`].
    Layout(LayoutParams),
    /// [`BROWSER_HISTORY`].
    History,
    /// [`BROWSER_NAVIGATE`].
    Navigate(NavigateParams),
    /// [`BROWSER_PAGES`].
    Pages,
    /// [`BROWSER_RECORD_START`].
    RecordStart(RecordStartParams),
    /// [`BROWSER_RECORD_STOP`].
    RecordStop,
    /// [`BROWSER_TABS`].
    Tabs,
    /// [`BROWSER_TAB_NEW`].
    TabNew(TabNewParams),
    /// [`BROWSER_TAB_CLOSE`].
    TabClose(TabParams),
    /// [`BROWSER_TAB_ACTIVATE`].
    TabActivate(TabParams),
    /// [`BROWSER_TAB_DUPLICATE`].
    TabDuplicate(TabParams),
    /// [`BROWSER_SHARE`]: answered by the host, never by the engine.
    Share(ShareParams),
    /// [`BROWSER_UNSHARE`]: answered by the host.
    Unshare(UnshareParams),
    /// [`BROWSER_REQUEST_ACCESS`]: answered by the host.
    RequestAccess(RequestAccessParams),
    /// [`BROWSER_RELEASE`]: answered by the host.
    Release(ReleaseParams),
}

impl BrowserRequest {
    /// The request `method` with `params`. Refuses an unknown method, params that are not an
    /// object, a `"v"` other than [`BROWSER_API`], an unknown field (`owner` among them: the
    /// page's owner is never the plugin's to name, decision 14) and a value out of its bounds.
    pub fn parse(method: &str, params: &Value) -> Result<Self, BrowserFailure> {
        let invalid = |why: String| BrowserFailure::Invalid(format!("{method}: {why}"));
        let mut fields = match params {
            Value::Object(fields) => fields.clone(),
            _ => return Err(invalid("the params must be an object".into())),
        };
        check_version(fields.remove("v")).map_err(invalid)?;
        if fields.contains_key("owner") {
            return Err(invalid(
                "`owner` is not a plugin's to name: Papote sets it from the call it serves".into(),
            ));
        }
        let request = match method {
            BROWSER_STATUS => fields_of::<NoParams>(fields).map(|_| Self::Status),
            BROWSER_OPEN => fields_of(fields).and_then(check_open).map(Self::Open),
            BROWSER_READ => fields_of(fields).and_then(check_read).map(Self::Read),
            BROWSER_LOGS => fields_of(fields).map(Self::Logs),
            BROWSER_WAIT_FOR => wait_fields(&fields)
                .and_then(|()| fields_of(fields))
                .and_then(check_wait)
                .map(Self::WaitFor),
            BROWSER_RESIZE => fields_of(fields)
                .and_then(|s: Size| check_size(Some(s.width), Some(s.height)).map(|()| s))
                .map(Self::Resize),
            BROWSER_CLICK => input::parse_click(fields).map(Self::Click),
            BROWSER_TYPE => input::parse_type(fields).map(Self::Type),
            BROWSER_PRESS => input::parse_press(fields).map(Self::Press),
            BROWSER_WHEEL => input::parse_wheel(fields).map(Self::Wheel),
            BROWSER_SCREENSHOT => capture::parse_screenshot(fields).map(Self::Screenshot),
            BROWSER_AUDIT => capture::parse_audit(fields).map(Self::Audit),
            BROWSER_LAYOUT => parse_layout(fields).map(Self::Layout),
            BROWSER_HISTORY => fields_of::<NoParams>(fields).map(|_| Self::History),
            BROWSER_NAVIGATE => fields_of(fields).map(Self::Navigate),
            BROWSER_PAGES => fields_of::<NoParams>(fields).map(|_| Self::Pages),
            BROWSER_RECORD_START => record::parse_record_start(fields).map(Self::RecordStart),
            BROWSER_RECORD_STOP => fields_of::<NoParams>(fields).map(|_| Self::RecordStop),
            BROWSER_TABS => fields_of::<NoParams>(fields).map(|_| Self::Tabs),
            BROWSER_TAB_NEW => fields_of(fields).map(Self::TabNew),
            BROWSER_TAB_CLOSE => fields_of(fields).map(Self::TabClose),
            BROWSER_TAB_ACTIVATE => fields_of(fields).map(Self::TabActivate),
            BROWSER_TAB_DUPLICATE => fields_of(fields).map(Self::TabDuplicate),
            BROWSER_SHARE => fields_of(fields).map(Self::Share),
            BROWSER_UNSHARE => fields_of(fields).map(Self::Unshare),
            BROWSER_REQUEST_ACCESS => fields_of(fields)
                .and_then(tabs::check_reason)
                .map(Self::RequestAccess),
            BROWSER_RELEASE => fields_of(fields).map(Self::Release),
            _ => {
                return Err(BrowserFailure::Invalid(format!(
                    "the core answers no {method:?}"
                )));
            }
        };
        request.map_err(invalid)
    }

    /// The method this request answers.
    pub fn method(&self) -> &'static str {
        match self {
            Self::Status => BROWSER_STATUS,
            Self::Open(_) => BROWSER_OPEN,
            Self::Read(_) => BROWSER_READ,
            Self::Logs(_) => BROWSER_LOGS,
            Self::WaitFor(_) => BROWSER_WAIT_FOR,
            Self::Resize(_) => BROWSER_RESIZE,
            Self::Click(_) => BROWSER_CLICK,
            Self::Type(_) => BROWSER_TYPE,
            Self::Press(_) => BROWSER_PRESS,
            Self::Wheel(_) => BROWSER_WHEEL,
            Self::Screenshot(_) => BROWSER_SCREENSHOT,
            Self::Audit(_) => BROWSER_AUDIT,
            Self::Layout(_) => BROWSER_LAYOUT,
            Self::History => BROWSER_HISTORY,
            Self::Navigate(_) => BROWSER_NAVIGATE,
            Self::Pages => BROWSER_PAGES,
            Self::RecordStart(_) => BROWSER_RECORD_START,
            Self::RecordStop => BROWSER_RECORD_STOP,
            Self::Tabs => BROWSER_TABS,
            Self::TabNew(_) => BROWSER_TAB_NEW,
            Self::TabClose(_) => BROWSER_TAB_CLOSE,
            Self::TabActivate(_) => BROWSER_TAB_ACTIVATE,
            Self::TabDuplicate(_) => BROWSER_TAB_DUPLICATE,
            Self::Share(_) => BROWSER_SHARE,
            Self::Unshare(_) => BROWSER_UNSHARE,
            Self::RequestAccess(_) => BROWSER_REQUEST_ACCESS,
            Self::Release(_) => BROWSER_RELEASE,
        }
    }
}

pub(super) fn check_version(v: Option<Value>) -> Result<(), String> {
    match v {
        None => Ok(()),
        Some(Value::Number(n)) if n.as_u64() == Some(u64::from(BROWSER_API)) => Ok(()),
        Some(other) => Err(format!(
            "this core speaks version {BROWSER_API} of the browser requests, not {other}"
        )),
    }
}

/// The method's own fields as `T`; an unknown one is refused.
pub(super) fn fields_of<T: DeserializeOwned>(fields: Map<String, Value>) -> Result<T, String> {
    serde_json::from_value(Value::Object(fields)).map_err(|e| e.to_string())
}

fn check_size(width: Option<u32>, height: Option<u32>) -> Result<(), String> {
    if let Some(w) = width.filter(|w| !WIDTHS.contains(w)) {
        return Err(format!(
            "width {w} is out of {}..={}",
            WIDTHS.start(),
            WIDTHS.end()
        ));
    }
    if let Some(h) = height.filter(|h| !HEIGHTS.contains(h)) {
        return Err(format!(
            "height {h} is out of {}..={}",
            HEIGHTS.start(),
            HEIGHTS.end()
        ));
    }
    Ok(())
}

fn check_timeout(ms: Option<u32>, max: u32) -> Result<(), String> {
    match ms {
        Some(ms) if ms == 0 || ms > max => Err(format!("timeoutMs must be 1 to {max}")),
        _ => Ok(()),
    }
}

pub(super) fn check_query(what: &str, query: &str) -> Result<(), String> {
    if query.is_empty() || query.chars().count() > MAX_QUERY {
        return Err(format!("{what} must be 1 to {MAX_QUERY} characters"));
    }
    Ok(())
}

fn check_open(params: OpenParams) -> Result<OpenParams, String> {
    let url = params.url.trim();
    if url.is_empty() || url.chars().count() > MAX_URL {
        return Err(format!("url must be 1 to {MAX_URL} characters"));
    }
    if url.chars().any(char::is_control) {
        return Err("url holds a control character".into());
    }
    check_size(params.width, params.height)?;
    check_timeout(params.timeout_ms, MAX_OPEN_TIMEOUT_MS)?;
    let storage = &params.local_storage;
    if storage.len() > MAX_LOCAL_STORAGE {
        return Err(format!(
            "localStorage holds more than {MAX_LOCAL_STORAGE} entries"
        ));
    }
    let bytes: usize = storage.iter().map(|(k, v)| k.len() + v.len()).sum();
    if bytes > MAX_LOCAL_STORAGE_BYTES {
        return Err("localStorage holds more than 1 MiB".into());
    }
    if storage.keys().any(String::is_empty) {
        return Err("a localStorage key is empty".into());
    }
    Ok(OpenParams {
        url: url.to_owned(),
        ..params
    })
}

fn check_read(params: ReadParams) -> Result<ReadParams, String> {
    if let Some(selector) = &params.selector {
        if params.form != ReadForm::Text {
            return Err("selector is for `as: \"text\"` only".into());
        }
        check_query("selector", selector)?;
    }
    Ok(params)
}

/// `wait_for`'s fields, checked by hand: serde's `flatten` neither refuses an unknown field nor
/// a second target.
fn wait_fields(fields: &Map<String, Value>) -> Result<(), String> {
    if let Some(unknown) = fields
        .keys()
        .find(|k| !["text", "selector", "timeoutMs"].contains(&k.as_str()))
    {
        return Err(format!("unknown field `{unknown}`"));
    }
    match (fields.contains_key("text"), fields.contains_key("selector")) {
        (true, false) | (false, true) => Ok(()),
        _ => Err("give exactly one of `text` and `selector`".into()),
    }
}

fn check_wait(params: WaitForParams) -> Result<WaitForParams, String> {
    match &params.target {
        WaitTarget::Text(t) => check_query("text", t)?,
        WaitTarget::Selector(s) => check_query("selector", s)?,
    }
    check_timeout(params.timeout_ms, MAX_WAIT_MS)?;
    Ok(params)
}
