//! Tabs (wiki: Browser plugin redesign): the person has several pages, the agents' pages are
//! listed beside them, and a person's tab may be **shared** with a conversation.
//!
//! - **A tab is named** by a string, [`TabRef`]: `t3` for the person's third tab, or a
//!   conversation id (`c_…`) for that conversation's own headless page. The engine's page owner of
//!   the first is [`PageOwner::Tab`], of the second [`PageOwner::Conversation`]; `PageOwner::Person`
//!   stays what it was, the person's page, and means **the active tab**.
//! - **Listing** answers a [`TabList`]: each [`TabInfo`] has the address, title, favicon and
//!   loading state, the owner and, for a person's tab, who it is shared with ([`TabShare`]).
//! - **Sharing** gives a conversation an [`AccessLevel`] on a person's tab, for one site. The
//!   registry is [`super::TabAccess`]; the host checks it at each call of an agent that names
//!   a `tab`.
//!
//! The parameters here are the ones of the requests of the tab family ([`BROWSER_TABS`] and the
//! others), parsed with [`super::BrowserRequest::parse`].

use super::{BrowserFailure, BrowserRequest, PageOwner};
use crate::ids::ConversationId;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use ts_rs::TS;

/// The most tabs the person has open at once, **every workspace's counted**: each is a page of
/// the one engine, so the cap bounds its memory however many workspaces there are.
pub const MAX_TABS: usize = 20;

/// A person's tab: its number, kept for the Papote session and never used again.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize, TS)]
#[ts(export, rename = "BrowserTabId")]
pub struct TabId(pub u32);

impl std::fmt::Display for TabId {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "t{}", self.0)
    }
}

/// What a tab is called in the API: the person's tab (`t3`) or a conversation's page (its id).
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum TabRef {
    /// One of the person's tabs.
    Person(TabId),
    /// The page of an agent's conversation.
    Agent(ConversationId),
}

impl TabRef {
    /// Reads `text` (`t3` or a conversation id).
    ///
    /// # Errors
    /// Why `text` names no tab, in words for the caller.
    pub fn parse(text: &str) -> Result<Self, String> {
        if let Some(number) = text.strip_prefix('t') {
            return match number.parse::<u32>() {
                Ok(n) if !number.starts_with('+') => Ok(Self::Person(TabId(n))),
                _ => Err(format!(
                    "{text:?} is not a tab: write t<number>, as list_tabs gives"
                )),
            };
        }
        ConversationId::parse(text)
            .map(Self::Agent)
            .map_err(|_| format!("{text:?} is not a tab: write t<number> or a conversation id"))
    }

    /// The page owner of this tab.
    pub fn owner(&self) -> PageOwner {
        match self {
            Self::Person(id) => PageOwner::Tab(*id),
            Self::Agent(id) => PageOwner::Conversation(id.clone()),
        }
    }

    /// The name of `owner`'s page as a tab; `None` for the person's page alias, which names no
    /// tab until the engine resolves it.
    pub fn of(owner: &PageOwner) -> Option<Self> {
        match owner {
            PageOwner::Person => None,
            PageOwner::Tab(id) => Some(Self::Person(*id)),
            PageOwner::Conversation(id) => Some(Self::Agent(id.clone())),
        }
    }
}

impl std::fmt::Display for TabRef {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Person(id) => write!(f, "{id}"),
            Self::Agent(id) => write!(f, "{id}"),
        }
    }
}

/// How far a conversation may use a person's tab. `read` sees the page (text, accessibility
/// tree, screenshots, logs); `control` also clicks, types, presses, scrolls and navigates.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename = "BrowserAccessLevel")]
pub enum AccessLevel {
    /// See the page.
    Read,
    /// See it and act on it. Only one conversation controls a tab at a time.
    Control,
}

impl std::fmt::Display for AccessLevel {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::Read => "read",
            Self::Control => "control",
        })
    }
}

/// How long a share lasts.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename = "BrowserShareDuration")]
pub enum ShareDuration {
    /// Until the end of the agent's turn.
    Turn,
    /// Until the person stops sharing, the agent releases, or the conversation ends.
    #[default]
    UntilStopped,
}

/// A conversation's access to a person's tab.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename = "BrowserTabShare")]
pub struct TabShare {
    /// The conversation.
    pub conversation: ConversationId,
    /// What it may do.
    pub level: AccessLevel,
    /// The site the share covers (the page's host). The share ends when the tab goes to another.
    pub site: String,
    /// How long it lasts.
    pub duration: ShareDuration,
}

/// One tab, as the list gives it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename = "BrowserTab")]
pub struct TabInfo {
    /// The tab's name for the API (`tab` of the requests): `t3` or a conversation id.
    pub id: String,
    /// What a stream names to draw it (`ui-browser`'s `page`): `{ "tab": 3 }` or
    /// `{ "conversation": "c_…" }`.
    pub page: PageOwner,
    /// `"person"` for the person's tabs, `{ "conversation": … }` for an agent's page.
    pub owner: PageOwner,
    /// Its address now; empty while unknown (a page busy with its agent's call, or closed).
    pub url: String,
    /// Its title now (page content).
    pub title: String,
    /// The address of its icon, when the page names one.
    pub favicon: Option<String>,
    /// Whether a document is loading.
    pub loading: bool,
    /// Whether it is the person's active tab.
    pub active: bool,
    /// Whether the page went (the browser stopped): `open` an address in it again.
    pub closed: bool,
    /// Who may see or control it besides the person. Empty on an agent's page.
    pub shares: Vec<TabShare>,
    /// For an agent asking: what it may do on this tab. `null` for the person's own list.
    pub access: Option<AccessLevel>,
    /// The engine's error code as it gives it (`net::ERR_CONNECTION_REFUSED`) while the tab's
    /// main frame shows the engine's own error page, so the view draws its own error; absent
    /// for any other document, and in an agent's list.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub load_error: Option<String>,
    /// While `loading`, the address the main frame's navigation under way goes to (the last
    /// redirect's), so a view opened or reloaded meanwhile can show it; absent when nothing
    /// loads or the engine has not asked for the document yet. Told as `url` is: an agent sees
    /// it only on its own page, or on a tab shared with it when it is on the share's site.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub loading_url: Option<String>,
}

impl TabInfo {
    /// The tab named `id` that `page` draws, the person's unless `page` is a conversation's:
    /// nothing known of its page yet, not active, not closed, shared with nobody.
    pub fn new(id: impl Into<String>, page: PageOwner) -> Self {
        Self {
            id: id.into(),
            owner: match page {
                PageOwner::Conversation(_) => page.clone(),
                _ => PageOwner::Person,
            },
            page,
            url: String::new(),
            title: String::new(),
            favicon: None,
            loading: false,
            active: false,
            closed: false,
            shares: Vec::new(),
            access: None,
            load_error: None,
            loading_url: None,
        }
    }
}

/// `browser.tabs`: the tabs the caller may see, and the active one.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename = "BrowserTabs")]
pub struct TabList {
    /// In order: the person's tabs, then the agents' pages.
    pub tabs: Vec<TabInfo>,
    /// The person's active tab (`t3`); `null` when they have none.
    pub active: Option<String>,
}

/// `browser.tab_new`: opens a tab, on `url` when given (else a blank page); the new tab becomes
/// the active one.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize, TS)]
#[serde(deny_unknown_fields)]
#[ts(export, rename = "BrowserTabNewParams")]
pub struct TabNewParams {
    /// An http or https address, or `about:blank`.
    #[serde(default)]
    pub url: Option<String>,
}

/// `browser.tab_close`, `tab_activate` and `tab_duplicate`: the tab they act on.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(deny_unknown_fields)]
#[ts(export, rename = "BrowserTabParams")]
pub struct TabParams {
    /// The tab's name (`t3`).
    pub tab: String,
}

/// `browser.share`: the person shares a tab with a conversation (the person's view only).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[ts(export, rename = "BrowserShareParams")]
pub struct ShareParams {
    /// The person's tab (`t3`).
    pub tab: String,
    /// The conversation to share it with.
    pub conversation: ConversationId,
    /// What it may do. Sharing again changes the level.
    pub level: AccessLevel,
    /// How long; until stopped when left out.
    #[serde(default)]
    pub duration: ShareDuration,
}

/// `browser.unshare`: the person stops sharing (the person's view only). Also drops the site
/// permission the conversation was granted for the tab's site, so it asks again.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[ts(export, rename = "BrowserUnshareParams")]
pub struct UnshareParams {
    /// The person's tab (`t3`).
    pub tab: String,
    /// Only this conversation's share; every share of the tab when left out.
    #[serde(default)]
    pub conversation: Option<ConversationId>,
}

/// `browser.request_access`: an agent asks the person for access to a tab (agents only).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[ts(export, rename = "BrowserRequestAccessParams")]
pub struct RequestAccessParams {
    /// The person's tab (`t3`).
    pub tab: String,
    /// `read` or `control`.
    pub level: AccessLevel,
    /// Why, one line the person reads on the card.
    pub reason: String,
}

/// `browser.release`: an agent gives up its access to a tab (agents only).
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize, TS)]
#[serde(deny_unknown_fields)]
#[ts(export, rename = "BrowserReleaseParams")]
pub struct ReleaseParams {
    /// The tab; every tab the agent holds when left out.
    #[serde(default)]
    pub tab: Option<String>,
}

/// How a `request_access` was settled.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename = "BrowserGrantScope")]
pub enum GrantScope {
    /// The agent already held that access.
    Already,
    /// Allowed without a card: the person allowed that site until restart earlier.
    Remembered,
    /// The person pressed Allow once: it lasts until the end of the turn.
    Once,
    /// The person pressed Allow on the site until restart.
    Site,
}

/// `browser.request_access`'s answer: the access the agent now holds (a refusal is an error).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename = "BrowserAccessGranted")]
pub struct AccessGranted {
    /// The tab.
    pub tab: String,
    /// The access held now.
    pub level: AccessLevel,
    /// The site it covers: navigating the tab to another ends it.
    pub site: String,
    /// How it was settled.
    pub scope: GrantScope,
}

/// `browser.release`'s answer.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename = "BrowserReleased")]
pub struct Released {
    /// The tabs the agent no longer has access to.
    pub released: Vec<String>,
}

/// Whether `method`'s own params hold the `tab` it acts on (the tab family), rather than the
/// request being an ordinary one that may name a `tab` beside its params.
pub(super) fn names_its_tab(method: &str) -> bool {
    use super::{
        BROWSER_RELEASE, BROWSER_REQUEST_ACCESS, BROWSER_SHARE, BROWSER_TAB_ACTIVATE,
        BROWSER_TAB_CLOSE, BROWSER_TAB_DUPLICATE, BROWSER_UNSHARE,
    };
    [
        BROWSER_TAB_CLOSE,
        BROWSER_TAB_ACTIVATE,
        BROWSER_TAB_DUPLICATE,
        BROWSER_SHARE,
        BROWSER_UNSHARE,
        BROWSER_REQUEST_ACCESS,
        BROWSER_RELEASE,
    ]
    .contains(&method)
}

/// The most characters of a `request_access` reason.
pub const MAX_REASON: usize = 300;

/// `request_access`'s reason checked: one trimmed line of 1 to [`MAX_REASON`] characters.
pub(super) fn check_reason(mut params: RequestAccessParams) -> Result<RequestAccessParams, String> {
    params.reason = params.reason.trim().to_owned();
    let one_line = !params.reason.contains(['\n', '\r']);
    if params.reason.is_empty() || params.reason.chars().count() > MAX_REASON || !one_line {
        return Err(format!(
            "reason must be one line of 1 to {MAX_REASON} characters: the person reads it on a card"
        ));
    }
    Ok(params)
}

impl BrowserRequest {
    /// As [`BrowserRequest::parse`] for a request that may name the `tab` it acts on (a string,
    /// `t3`, as [`TabRef`] reads it): the tab is taken out of `params` first, and the request is
    /// parsed from the rest. The tab-family requests carry their `tab` themselves: for those
    /// the params are parsed whole and the tab is `None`.
    ///
    /// # Errors
    /// As [`BrowserRequest::parse`], and a `tab` that is not a string.
    pub fn parse_tabbed(
        method: &str,
        params: &Value,
    ) -> Result<(Option<String>, Self), BrowserFailure> {
        let mut params = params.clone();
        let mut tab = None;
        if !names_its_tab(method)
            && let Some(fields) = params.as_object_mut()
            && let Some(named) = fields.remove("tab")
        {
            match named {
                Value::String(t) => tab = Some(t),
                other => {
                    return Err(BrowserFailure::Invalid(format!(
                        "{method}: tab must be a string such as \"t3\", not {other}"
                    )));
                }
            }
        }
        Self::parse(method, &params).map(|request| (tab, request))
    }
}

/// The site of an address: its lower-case host, for an http or https address. `None` for
/// anything else (`about:blank`, `file:`, a bad address): such a page cannot be shared.
pub fn site_of(url: &str) -> Option<String> {
    let parsed = url::Url::parse(url).ok()?;
    if !matches!(parsed.scheme(), "http" | "https") {
        return None;
    }
    parsed.host_str().map(str::to_ascii_lowercase)
}

/// What a person's tab that is not there answers: the engine says it of a tab closed or never
/// opened, and of another workspace's tab, in the same words, and the host of a tab an agent of
/// another workspace names: a caller cannot tell one from the other.
pub fn no_tab(tab: TabId) -> BrowserFailure {
    BrowserFailure::Failed(format!(
        "there is no tab {tab}: it was closed, or never opened"
    ))
}

/// Why `tab` cannot be duplicated: it has no address now (blank, closed, busy, or no such page).
/// The engine says it of a page it lacks, and the host of another workspace's agent page, in the
/// same words: a view cannot tell the second from the first.
pub fn nothing_to_duplicate(tab: &TabRef) -> BrowserFailure {
    BrowserFailure::Failed(format!(
        "{tab} has no address to duplicate (it is blank, closed or busy)"
    ))
}

#[cfg(test)]
#[path = "tabs_tests.rs"]
mod tests;
