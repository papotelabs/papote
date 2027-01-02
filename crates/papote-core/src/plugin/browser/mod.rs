//! The `browser.*` core request family: what a plugin's backend asks of the core's browser
//! service (wiki: Browser plugin › Contributions › 1. Core browser service; decision 11).
//!
//! The engine, its pages and its pixels belong to the core; the plugin names what it wants and
//! asks. This module holds the family's shape and its pure parts: the methods, the page's owner,
//! the parameters as parsed and checked ([`BrowserRequest::parse`]), the answers, and the
//! [`BrowserSource`] port the host answers through. The engine itself does IO and lives in the
//! `papote-browser` crate, which implements the port.
//!
//! **Versioned** (decision 11's cost: a plugin-to-core API kept compatible): the family is at
//! [`BROWSER_API`]; `browser.status` answers it and every request may carry `"v"`, refused when
//! it names a version this core does not speak. A later version only adds.
//!
//! **Granted and owned** (piece 7, decision 14): only a plugin granted `permissions.host:
//! ["browser"]` is answered, and the plugin never names whose page it is. Its runner relays each
//! request with the id of the message it is serving ([`RelayedRequest`]); the host knows who
//! sent that message: an agent's tool call (that conversation's page) or the person's view (the
//! person's page). A request made while serving anything else (a timer, a slot call) is refused.
//!
//! **Limited for agents** (piece 4, decision 3): an agent's page opens local hosts and those of
//! the plugin's `allowedHosts` setting, refuses private addresses and `file:`, and holds any
//! other host for the person's go-ahead ([`origin`], [`OriginDesk`]); its own requests reach
//! any public host but no private one, and what an agent reads from it is marked untrusted
//! ([`mark_untrusted`]). The person's page is not limited ([`PageAccess`]).
//!
//! The family: [`BROWSER_STATUS`], [`BROWSER_OPEN`], [`BROWSER_READ`], [`BROWSER_LOGS`],
//! [`BROWSER_WAIT_FOR`] and [`BROWSER_RESIZE`]; the input, [`BROWSER_CLICK`], [`BROWSER_TYPE`],
//! [`BROWSER_PRESS`] and [`BROWSER_WHEEL`]; [`BROWSER_SCREENSHOT`] and [`BROWSER_AUDIT`]
//! (axe-core) and [`BROWSER_LAYOUT`] (display defects, by a script over the boxes); the page's
//! history, [`BROWSER_HISTORY`] and [`BROWSER_NAVIGATE`]; and
//! [`BROWSER_PAGES`], the agents' pages open now; [`BROWSER_RECORD_START`] and
//! [`BROWSER_RECORD_STOP`], a video of a page ([`record`]). The streams to the shell and the person's
//! input to a page are in [`screencast`].
//!
//! **Tabs** ([`tabs`], [`TabAccess`]): the person has several pages. [`BROWSER_TABS`],
//! [`BROWSER_TAB_NEW`], [`BROWSER_TAB_CLOSE`], [`BROWSER_TAB_ACTIVATE`] and
//! [`BROWSER_TAB_DUPLICATE`] list and manage them (the person's view; an agent's `tabs` lists its
//! own page and what is shared with it); [`BROWSER_SHARE`] and [`BROWSER_UNSHARE`] share a tab with
//! a conversation (read or control; the person's view); [`BROWSER_REQUEST_ACCESS`] and
//! [`BROWSER_RELEASE`] are the agent's side. Every ordinary request may name the `tab` it acts on
//! beside its params. The host answers the family of tabs and checks the shares at each call; the
//! engine only keys its pages by [`PageOwner::Tab`].
//!
//! Apart from the pages: [`BROWSER_CHECK`], whether a URL answers, for a view of the plugin, in
//! a throwaway page that no owner has ([`check`], [`BrowserSource::check`]).

mod access;
mod answer;
mod capture;
pub mod check;
mod desk;
mod home;
mod input;
mod layout;
pub mod origin;
mod record;
mod request;
pub mod save_path;
pub mod screencast;
pub mod tabs;
mod untrusted;

pub use access::{AccessRefusal, Revoked, TabAccess};
pub use check::{CHECK_TIMEOUT_MS, CheckParams, Checked, THUMBNAIL_MAX_SIDE, Thumbnail, check_url};
pub use desk::{Held, HoldTicket, OriginDesk, OriginHold};
pub use home::of_workspace;
pub use origin::{OriginRules, PageAccess, Verdict, is_local_address};
pub use tabs::{
    AccessGranted, AccessLevel, GrantScope, MAX_TABS, ReleaseParams, Released, RequestAccessParams,
    ShareDuration, ShareParams, TabId, TabInfo, TabList, TabNewParams, TabParams, TabRef, TabShare,
    UnshareParams, no_tab, nothing_to_duplicate, site_of,
};
pub use untrusted::{UNTRUSTED_CLOSE, UNTRUSTED_OPEN, mark_untrusted};

pub use answer::{
    AgentPage, AgentPages, BrowserAnswer, BrowserStatus, Clicked, EngineState, History, LogEntry,
    Logs, Opened, PageState, Point, Pressed, Problems, ReadAnswer, Resized, ScrollContainer,
    ScrollOffset, Scrolled, Typed, Waited, Wheeled,
};
pub use capture::{
    AUDIT_EXAMPLES, AUDIT_SUMMARY_CHARS, Audit, AuditParams, Highlight, Highlighted,
    MAX_HIGHLIGHT_LABEL, MAX_HIGHLIGHTS, SAVE_TO_EXTENSIONS, SCREENSHOT_CUT, SCREENSHOT_MAX_BYTES,
    SCREENSHOT_MAX_SIDE, Screenshot, ScreenshotParams, ShotOf, ShotTarget, Violation,
    ViolationNode,
};
pub use input::{
    ClickParams, DEFAULT_HOLD_MS, DEFAULT_WHEEL_STEPS, Locator, MAX_DELTA, MAX_HOLD_MS, MAX_TYPED,
    MAX_WHEEL_STEPS, Modifier, MouseButton, PressParams, TypeParams, WheelAt, WheelParams,
};
pub use layout::{
    LAYOUT_EXAMPLES, LAYOUT_KINDS, LAYOUT_SUMMARY_CHARS, Layout, LayoutChecked, LayoutDefect,
    LayoutExample, LayoutParams, layout_help, layout_rank,
};
pub use record::{
    MAX_RECORDING, RECORD_EXTENSIONS, RecordStartParams, RecordStarted, Recorded, StoppedBy,
};
pub use request::{
    BrowserRequest, DEFAULT_HEIGHT, DEFAULT_OPEN_TIMEOUT_MS, DEFAULT_WAIT_MS, DEFAULT_WIDTH,
    LogsParams, MAX_LOCAL_STORAGE, MAX_OPEN_TIMEOUT_MS, MAX_URL, MAX_WAIT_MS, NavigateAction,
    NavigateParams, OpenParams, ReadForm, ReadParams, ResizeParams, Size, WaitForParams,
    WaitTarget,
};

use crate::ids::{ConversationId, WorkspaceSlug};
use async_trait::async_trait;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use ts_rs::TS;

/// The family's version this core speaks. A request whose `"v"` is another is refused.
pub const BROWSER_API: u32 = 1;

/// Every method of the family starts with this.
pub const BROWSER_PREFIX: &str = "browser.";
/// Which engine runs and the pages open: [`BrowserStatus`].
pub const BROWSER_STATUS: &str = "browser.status";
/// Opens a URL in the owner's page: [`OpenParams`], answered [`Opened`].
pub const BROWSER_OPEN: &str = "browser.open";
/// The owner's page as text, accessibility tree or scroll containers: [`ReadParams`],
/// answered [`ReadAnswer`].
pub const BROWSER_READ: &str = "browser.read";
/// The page's console messages, exceptions and failed requests since its last `open`:
/// [`LogsParams`], answered [`Logs`].
pub const BROWSER_LOGS: &str = "browser.logs";
/// Waits for text or an element: [`WaitForParams`], answered [`Waited`].
pub const BROWSER_WAIT_FOR: &str = "browser.wait_for";
/// Changes the page's size: [`ResizeParams`], answered [`Resized`].
pub const BROWSER_RESIZE: &str = "browser.resize";
/// Clicks one element: [`ClickParams`], answered [`Clicked`].
pub const BROWSER_CLICK: &str = "browser.click";
/// Types into one field: [`TypeParams`], answered [`Typed`].
pub const BROWSER_TYPE: &str = "browser.type";
/// Presses one key with modifiers, held: [`PressParams`], answered [`Pressed`].
pub const BROWSER_PRESS: &str = "browser.press";
/// Sends mouse-wheel events at an element or a point: [`WheelParams`],
/// answered [`Wheeled`].
pub const BROWSER_WHEEL: &str = "browser.wheel";
/// Takes a screenshot of the window, the whole page or one element, saved as a file:
/// [`ScreenshotParams`], answered [`Screenshot`].
pub const BROWSER_SCREENSHOT: &str = "browser.screenshot";
/// Runs axe-core, bundled with the core, on the page: [`AuditParams`], answered [`Audit`].
pub const BROWSER_AUDIT: &str = "browser.audit";
/// Checks the page's boxes for display defects, a heuristic run in the core's world of the page:
/// [`LayoutParams`], answered [`Layout`].
pub const BROWSER_LAYOUT: &str = "browser.layout";
/// Where the page is in its history: no params, answered [`History`].
pub const BROWSER_HISTORY: &str = "browser.history";
/// Back, Forward, Reload or Stop: [`NavigateParams`], answered [`History`].
pub const BROWSER_NAVIGATE: &str = "browser.navigate";
/// The agents' pages open now, for the person's view only: no params, answered [`AgentPages`].
pub const BROWSER_PAGES: &str = "browser.pages";
/// Starts a video of the owner's page, saved as a `.webm` file: [`RecordStartParams`], answered
/// [`RecordStarted`].
pub const BROWSER_RECORD_START: &str = "browser.record_start";
/// Stops the owner's recording and saves it: no params, answered [`Recorded`]. A recording that
/// stopped by itself (the cap, a page that closed) is answered once.
pub const BROWSER_RECORD_STOP: &str = "browser.record_stop";
/// Whether a URL answers, in a throwaway page of no owner, for a view: [`CheckParams`],
/// answered [`Checked`]. Not a [`BrowserRequest`]: it acts on no owner's page.
pub const BROWSER_CHECK: &str = "browser.check";
/// The tabs the caller may see: no params, answered [`TabList`]. The person sees theirs and
/// every agent page of the workspace; an agent sees its own page and the tabs shared with it.
pub const BROWSER_TABS: &str = "browser.tabs";
/// Opens a tab of the person's, the active one: [`TabNewParams`], answered [`TabInfo`]. The
/// person's view only.
pub const BROWSER_TAB_NEW: &str = "browser.tab_new";
/// Closes a tab: [`TabParams`], answered [`TabList`]. A person's tab ends its shares; an agent's
/// page closes. The person's view only.
pub const BROWSER_TAB_CLOSE: &str = "browser.tab_close";
/// Makes a person's tab the active one (the one `browser.*` requests of the view without a `tab`
/// act on): [`TabParams`], answered [`TabList`]. The person's view only.
pub const BROWSER_TAB_ACTIVATE: &str = "browser.tab_activate";
/// Opens a new tab at the address of a person's tab: [`TabParams`], answered [`TabInfo`]. The
/// person's view only.
pub const BROWSER_TAB_DUPLICATE: &str = "browser.tab_duplicate";
/// The person shares a tab with a conversation: [`ShareParams`], answered [`TabList`]. The
/// person's view only.
pub const BROWSER_SHARE: &str = "browser.share";
/// The person stops sharing a tab: [`UnshareParams`], answered [`TabList`]. The person's view
/// only.
pub const BROWSER_UNSHARE: &str = "browser.unshare";
/// An agent asks the person for access to a tab, on a card: [`RequestAccessParams`], answered
/// [`AccessGranted`]. Agents only.
pub const BROWSER_REQUEST_ACCESS: &str = "browser.request_access";
/// An agent gives up its access to a tab: [`ReleaseParams`], answered [`Released`]. Agents
/// only.
pub const BROWSER_RELEASE: &str = "browser.release";

/// A `browser.*` request as a plugin's runner sends it to the host: the plugin's params as it
/// wrote them, and the JSON-RPC id of the host's message the runner was serving when the plugin
/// asked (`None` when serving none, or a notification). The runner, not the plugin, fills
/// `serving`; the host turns it into the page's owner and never reads an owner from the plugin.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RelayedRequest {
    /// The id of the message being served.
    pub serving: Option<u64>,
    /// The plugin's params, checked by [`BrowserRequest::parse`].
    pub params: serde_json::Value,
}

/// Whose page it is. **One page per owner** (wiki: Browser plugin › 2. Agent tools: "each
/// conversation gets its own page, so two agents never fight over one"); the person's pages are
/// apart from every agent's. On the wire `"person"` or `{ "conversation": "c_…" }`.
///
/// The person has several pages, their **tabs** ([`tabs`], at most [`MAX_TABS`]); each is a
/// [`PageOwner::Tab`] of one workspace. `Person` is the person's page without a tab named: the
/// engine resolves it to the calling workspace's **active** tab (making one there when it has
/// none), so a caller that knows nothing of tabs acts on the page the person sees.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename = "BrowserPageOwner")]
pub enum PageOwner {
    /// The person, browsing in the Browser tab: their active tab.
    Person,
    /// One of the person's tabs.
    Tab(TabId),
    /// A conversation's agent, driving its page headlessly.
    Conversation(ConversationId),
}

impl std::fmt::Display for PageOwner {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Person => f.write_str("the person's page"),
            Self::Tab(id) => write!(f, "the person's tab {id}"),
            Self::Conversation(id) => write!(f, "the page of conversation {id}"),
        }
    }
}

impl PageOwner {
    /// Whether this is one of the person's own pages (their active tab, or a tab): not an
    /// agent's.
    pub fn is_person(&self) -> bool {
        matches!(self, Self::Person | Self::Tab(_))
    }
}

/// Why a `browser.*` request was not done. The message is written for the agent or the person.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum BrowserFailure {
    /// The request is malformed (an unknown method, a bad parameter): JSON-RPC `-32602`.
    #[error("{0}")]
    Invalid(String),
    /// The request was well formed but could not be done (no browser, the page failed to load,
    /// a wait that timed out): Papote's `-32001`.
    #[error("{0}")]
    Failed(String),
}

/// Where the host answers the `browser.*` family: the server's browser service
/// (`papote-browser`); [`NoBrowser`] where there is none.
///
/// Calls on one owner's page run one at a time (wiki: "Tools run one at a time per page");
/// calls on different owners' pages run at once.
#[async_trait]
pub trait BrowserSource: Send + Sync {
    /// Does `request` on `owner`'s page. `open` makes the page when the owner has none;
    /// `read`, `logs`, `wait_for` and the input requests need one open; `status` and `resize`
    /// do not.
    ///
    /// `access` is what the page may reach, as the host reads it at this call (the workspace's
    /// `allowedHosts` and what was lent may change between calls): the page's own requests are
    /// held to it from this call on, and an `open` it would not allow is refused. Text read
    /// from a [`PageAccess::Limited`] page comes marked untrusted.
    ///
    /// The person's tabs are each workspace's ([`BrowserSource::call_for`]): this call is made
    /// for no workspace, so it sees only the tabs of callers of none, which no view is.
    async fn call(
        &self,
        owner: PageOwner,
        access: PageAccess,
        request: BrowserRequest,
    ) -> Result<BrowserAnswer, BrowserFailure>;

    /// [`BrowserSource::call`] for `workspace` (`None`: no workspace), whose Browser plugin's
    /// `browser` setting is `program` (`None`: unset).
    ///
    /// **The person's tabs are the workspace's:** the tab list, a new tab, a copy and
    /// [`PageOwner::Person`] (the active tab) are `workspace`'s own, and a [`PageOwner::Tab`] or
    /// `t3` of another workspace is answered exactly as one that does not exist. The caller
    /// names the workspace from what it trusts about who asks (the runner's workspace), never
    /// from the request.
    ///
    /// When this call starts the engine, the engine runs `program`. The engine is every
    /// workspace's but the setting is each one's, so the program travels with the call that may
    /// start it, never through a value shared by every call. By default both are ignored, for
    /// sources that keep no tabs and run no program.
    async fn call_for(
        &self,
        program: Option<PathBuf>,
        workspace: Option<&WorkspaceSlug>,
        owner: PageOwner,
        access: PageAccess,
        request: BrowserRequest,
    ) -> Result<BrowserAnswer, BrowserFailure> {
        let _ = (program, workspace);
        self.call(owner, access, request).await
    }

    /// Closes `owner`'s page and forgets what was kept for it: the engine calls it when a
    /// conversation ends or is purged, so its page does not live on until the browser's idle
    /// stop. Nothing when the owner has no page or no browser runs; it never starts one.
    /// By default nothing, for sources that keep no pages.
    async fn close(&self, _owner: &PageOwner) {}

    /// `owner`'s conversation ended: its page stays open as one of the person's tabs of
    /// `workspace`, the conversation's, no longer guarded, and the tab's number is answered. A
    /// conversation of no workspace has no Browser tab that would show it: its page is closed.
    /// By default the page is closed, for sources that keep no tabs (nothing is answered).
    async fn adopt(&self, owner: &PageOwner, workspace: Option<&WorkspaceSlug>) -> Option<TabId> {
        let _ = workspace;
        self.close(owner).await;
        None
    }

    /// `workspace` was deleted: its tabs close, so none stays open where no view shows it, and
    /// their numbers are answered (for their shares to end). By default nothing.
    async fn close_workspace(&self, _workspace: &WorkspaceSlug) -> Vec<TabId> {
        Vec::new()
    }

    /// Loads `params.url` in a throwaway page of no owner, held to `rules` (the plugin's
    /// `allowedHosts`, nothing lent) as an agent's approved page is, answers what it found and
    /// closes the page, whether the call ends, fails or is dropped. Every owner's page is left
    /// as it was. The caller bounds the whole call ([`CheckParams::timeout`]) and checked the
    /// URL ([`check_url`]); the source checks it again. By default refused: no browser.
    async fn check(
        &self,
        _rules: OriginRules,
        _params: CheckParams,
    ) -> Result<Checked, BrowserFailure> {
        Err(BrowserFailure::Failed(
            "this Papote has no browser service".into(),
        ))
    }

    /// [`BrowserSource::check`] for a workspace whose `browser` setting is `program`, as
    /// [`BrowserSource::call_for`]. By default the program is ignored.
    async fn check_for(
        &self,
        program: Option<PathBuf>,
        rules: OriginRules,
        params: CheckParams,
    ) -> Result<Checked, BrowserFailure> {
        let _ = program;
        self.check(rules, params).await
    }
}

/// No browser service: every `browser.*` request is refused. Tests and a host without a server.
#[derive(Debug, Clone, Copy, Default)]
pub struct NoBrowser;

#[async_trait]
impl BrowserSource for NoBrowser {
    async fn call(
        &self,
        _owner: PageOwner,
        _access: PageAccess,
        _request: BrowserRequest,
    ) -> Result<BrowserAnswer, BrowserFailure> {
        Err(BrowserFailure::Failed(
            "this Papote has no browser service".into(),
        ))
    }
}

#[cfg(test)]
mod tests;
