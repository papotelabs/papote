//! The `browser.*` family as the host answers a runner (wiki: Browser plugin, decisions 11, 14
//! and 16), in this order:
//! 1. **The grant.** A plugin whose grant in its workspace, read at each request, lacks
//!    `permissions.host: ["browser"]` is refused (`-32001`), whatever it asks.
//! 2. **The owner.** The runner relays the plugin's params with the id of the message it is
//!    serving ([`RelayedRequest`]). The page is that message's caller's ([`crate::callers`]): an
//!    agent's tool call acts on its conversation's page, the call of a view the manifest marks
//!    `actsForPerson` on the person's. Another view's call, one naming no view, anything else
//!    (a timer, a slot call), or a message no longer waited for, is refused: a plugin never
//!    names the owner, so it can never reach a page that is not its caller's.
//! 3. **The origin rules** (piece 4, decision 3), for an agent's page only: the workspace's
//!    `allowedHosts` setting, read at each request, and the hosts the person allowed once for
//!    the conversation. An `open` of a private address or `file:` is refused (`-32001`);
//!    one of any other host neither local nor allowed is refused too, and held on the engine's
//!    desk ([`OriginDesk::hold`]): the engine then holds the agent's call on the gate's card
//!    and runs it again once the person allows it. The person's page is not limited.
//!    A screenshot's `saveTo` is resolved against the workspace folder here too
//!    ([`crate::requests_browser_save`]), for either owner; so is a recording's `path`
//!    ([`crate::requests_browser_record`]), for an agent's page only.
//! 4. **The request,** parsed and checked by the core's rules, then done by the core's browser
//!    ([`crate::Sandbox::browser`]) with what the page may reach ([`PageAccess`]). Bad params
//!    are `-32602`; a request that could not be done (no browser, a page that failed to load,
//!    a wait that timed out) is `-32001`.
//!
//! `browser.check` acts on no owner's page: after the grant it goes its own way, for any view
//! of the plugin ([`crate::requests_browser_check`]).

use papote_core::ids::{ConversationId, WorkspaceSlug};
use papote_core::plugin::browser::{
    BROWSER_CHECK, BrowserAnswer, BrowserFailure, BrowserRequest, Held, OriginHold, OriginRules,
    PageAccess, PageOwner, RelayedRequest, Verdict,
};
use papote_core::plugin::host::HostCapability;
use papote_core::plugin::names::PluginId;
use serde_json::Value;
use std::path::PathBuf;
use std::sync::{Arc, Weak};

use crate::callers::Callers;
use crate::host::Inner;
use crate::requests::Answer;
use crate::requests_browser_home::listed_here;
use crate::requests_browser_tabs as tabs;
use crate::requests_confirm::ConfirmAccess;
use crate::sandbox::BrowserLink;

use crate::rpc_codes::{INVALID_PARAMS, REFUSED};

/// Whether the plugin's grant holds `host: browser` now.
pub(crate) type Granted = Arc<dyn Fn() -> bool + Send + Sync>;

/// The origin rules now: the plugin's `allowedHosts` in its workspace and, for a conversation's
/// page, what was lent to the conversation (`None`: nothing lent, for `browser.check`).
pub(crate) type Rules = Arc<dyn Fn(Option<&ConversationId>) -> OriginRules + Send + Sync>;

/// What a runner's `browser.*` requests are answered with.
#[derive(Clone)]
pub(crate) struct BrowserAccess {
    /// The core's browser.
    pub link: BrowserLink,
    /// The grant check, read at each request.
    pub granted: Granted,
    /// Whether the grant also holds `browser.person`, read at each request: the person's page
    /// (unlimited by the origin rules) is answered only then, whatever the manifest marks.
    pub person_granted: Granted,
    /// Who each message the runner serves is for.
    pub callers: Callers,
    /// The rules of an agent's page, read at each request.
    pub rules: Rules,
    /// The plugin's `browser` setting in its workspace now, read at each request.
    pub program: Program,
    /// The plugin's `tellSites` setting now, read at each request: whether an agent's page
    /// loads carry the transparency header.
    pub tell_sites: TellSites,
    /// Whether a conversation is of this runner's workspace, as stored now
    /// ([`crate::requests_browser_home`]). `browser.pages` and the view's tab list name only
    /// those conversations' pages, and the view's tab requests and `share` treat any other
    /// conversation as one that does not exist, so a view never learns another workspace's
    /// pages ([`crate::requests_browser_tabs`]).
    pub home: crate::requests_browser_home::Home,
    /// The runner's workspace: every call to the engine is made for it, so the person's tabs
    /// the view lists, opens and acts on, and the active tab, are that workspace's own, and a
    /// tab of another is answered as one that does not exist. Taken from where the runner runs,
    /// never from a request. `None` only for a runner with no workspace (the default, tests).
    pub workspace: Option<WorkspaceSlug>,
    /// The workspace's folder now, where a screenshot's `saveTo` lands.
    pub folder: crate::requests_terminal::FolderNow,
    /// Whether a `browser.check` of this runner (one plugin in one workspace) runs now: a
    /// second one is refused meanwhile.
    pub checking: crate::requests_browser_check::Checking,
    /// What puts a card to the person, for an agent's `request_access`; none: it is refused.
    pub confirm: Option<ConfirmAccess>,
}

/// The program the plugin's `browser` setting names, if it holds one.
pub(crate) type Program = Arc<dyn Fn() -> Option<PathBuf> + Send + Sync>;

/// The `browser` setting of `plugin` in `ws`, read from the host `inner` like `allowedHosts`:
/// a `sensitive` value the person has not approved resolves to its default, empty, so a
/// hand-edited file cannot choose a program to run. `None` for an empty value or a gone host.
pub(crate) fn program(inner: Weak<Inner>, ws: WorkspaceSlug, plugin: PluginId) -> Program {
    Arc::new(move || {
        let values = inner
            .upgrade()
            .and_then(|inner| inner.settings_answer(&ws, plugin.as_str()))?;
        let path = values.get("browser")?.as_str()?.trim();
        (!path.is_empty()).then(|| PathBuf::from(path))
    })
}

/// Whether the plugin's setting `tellSites` is on now.
pub(crate) type TellSites = Arc<dyn Fn() -> bool + Send + Sync>;

/// The `tellSites` setting of `plugin` in `ws`, read from the host `inner` like `allowedHosts`:
/// on unless the person turned it off (its default; a missing or non-boolean value is on).
/// Off once the host is gone.
pub(crate) fn tell_sites(inner: Weak<Inner>, ws: WorkspaceSlug, plugin: PluginId) -> TellSites {
    Arc::new(move || {
        inner.upgrade().is_some_and(|inner| {
            inner
                .settings_answer(&ws, plugin.as_str())
                .is_none_or(|values| tell_sites_in(&values))
        })
    })
}

/// The `tellSites` value of the plugin's settings `values`: on unless it is `false`.
pub(crate) fn tell_sites_in(values: &Value) -> bool {
    values
        .get("tellSites")
        .and_then(Value::as_bool)
        .unwrap_or(true)
}

impl Default for BrowserAccess {
    /// No browser, nothing granted, no callers: every request is refused.
    fn default() -> Self {
        Self {
            link: BrowserLink::default(),
            granted: Arc::new(|| false),
            person_granted: Arc::new(|| false),
            callers: Callers::default(),
            rules: Arc::new(|_| OriginRules::default()),
            program: Arc::new(|| None),
            tell_sites: Arc::new(|| false),
            home: crate::requests_browser_home::nobody(),
            workspace: None,
            folder: Arc::new(|| None),
            checking: Default::default(),
            confirm: None,
        }
    }
}

/// The grant check of `plugin` in `ws`, read from the host `inner` (the recorded grant, widened
/// by what an **Allow once** lends): a grant revoked while the runner runs applies to its next
/// request. False once the host is gone.
pub(crate) fn granted(inner: Weak<Inner>, ws: WorkspaceSlug, plugin: PluginId) -> Granted {
    holds(inner, ws, plugin, HostCapability::Browser)
}

/// The `browser.person` check of `plugin` in `ws`, read like [`granted`].
pub(crate) fn person_granted(inner: Weak<Inner>, ws: WorkspaceSlug, plugin: PluginId) -> Granted {
    holds(inner, ws, plugin, HostCapability::BrowserPerson)
}

/// What the runner of `plugin` in `ws` is answered with, read from the host `inner`.
pub(crate) fn access(
    me: &Weak<Inner>,
    ws: &WorkspaceSlug,
    plugin: &PluginId,
    link: &BrowserLink,
    callers: &Callers,
    confirm: ConfirmAccess,
) -> BrowserAccess {
    BrowserAccess {
        confirm: Some(confirm),
        link: link.clone(),
        granted: granted(me.clone(), ws.clone(), plugin.clone()),
        person_granted: person_granted(me.clone(), ws.clone(), plugin.clone()),
        callers: callers.clone(),
        program: program(me.clone(), ws.clone(), plugin.clone()),
        tell_sites: tell_sites(me.clone(), ws.clone(), plugin.clone()),
        rules: rules(me.clone(), ws.clone(), plugin.clone(), link),
        folder: crate::requests_terminal::folder(me.clone(), ws.clone()),
        home: crate::requests_browser_home::home(me.clone(), ws.clone()),
        workspace: Some(ws.clone()),
        ..Default::default()
    }
}

/// Whether the grant of `plugin` in `ws` holds `capability` now, read from the host `inner`.
pub(crate) fn holds(
    inner: Weak<Inner>,
    ws: WorkspaceSlug,
    plugin: PluginId,
    capability: HostCapability,
) -> Granted {
    Arc::new(move || {
        inner
            .upgrade()
            .and_then(|inner| inner.widened_grant(&ws, plugin.as_str()))
            .is_some_and(|grant| grant.permissions.host.contains(&capability))
    })
}

/// The rules of `plugin`'s agents' pages in `ws`, read from the host `inner` (the settings
/// as last read, so a change of `allowedHosts` applies at the next request) and `link`'s
/// desk (what the person allowed once). Local hosts only once the host is gone.
pub(crate) fn rules(
    inner: Weak<Inner>,
    ws: WorkspaceSlug,
    plugin: PluginId,
    link: &BrowserLink,
) -> Rules {
    let desk = link.origins.clone();
    Arc::new(move |conversation| {
        let values = inner
            .upgrade()
            .and_then(|inner| inner.settings_answer(&ws, plugin.as_str()))
            .unwrap_or_default();
        let mut rules = OriginRules::from_settings(&values);
        for host in conversation.map(|c| desk.lent(c)).unwrap_or_default() {
            rules.lend(&host);
        }
        rules
    })
}

/// What `owner`'s page may reach for `request`: everything for the person; for an agent, the
/// rules, with an `open` they do not allow refused, and held for the person when they would
/// ask.
fn access_for(
    access: &BrowserAccess,
    plugin: &PluginId,
    method: &str,
    owner: &PageOwner,
    request: &BrowserRequest,
) -> Result<PageAccess, (i64, String)> {
    let PageOwner::Conversation(conversation) = owner else {
        return Ok(PageAccess::Unrestricted);
    };
    let rules = (access.rules)(Some(conversation));
    if let BrowserRequest::Open(params) = request {
        match rules.check_open(&params.url) {
            Verdict::Allowed => {}
            Verdict::Refused(why) => return Err((REFUSED, format!("{method}: {why}"))),
            Verdict::Ask(host) => {
                let hold = OriginHold {
                    host: host.clone(),
                    url: params.url.clone(),
                };
                let why = match access.link.origins.hold(conversation, plugin, hold) {
                    Held::OnTheCall => format!(
                        "{method}: Papote holds this call until the person allows {host}; \
                         the agent is told their answer"
                    ),
                    Held::NoCall => format!(
                        "{method}: {host} needs the person's go-ahead, which is asked only \
                         during an agent's tool call"
                    ),
                    Held::AlreadyHeld => format!(
                        "{method}: {host} needs the person's go-ahead, and this call already \
                         waits for it on another host"
                    ),
                    Held::SeveralCalls => format!(
                        "{method}: {host} needs the person's go-ahead, which Papote cannot ask \
                         while two calls of this plugin run at once; try again once one ends"
                    ),
                };
                return Err((REFUSED, why));
            }
        }
    }
    Ok(PageAccess::Limited(
        rules.with_tell_sites((access.tell_sites)()),
    ))
}

/// Answers `method` with `params` (a [`RelayedRequest`]) for a runner of `plugin`.
pub(crate) async fn answer(
    access: BrowserAccess,
    plugin: PluginId,
    method: String,
    params: Value,
) -> Answer {
    if !(access.granted)() {
        return Err((
            REFUSED,
            format!(
                "{method}: plugin {plugin} is not granted the browser \
                 (permissions.host: [\"browser\"])"
            ),
        ));
    }
    let relayed: RelayedRequest = serde_json::from_value(params).map_err(|e| {
        (
            INVALID_PARAMS,
            format!("{method}: not a relayed request: {e}"),
        )
    })?;
    if method == BROWSER_CHECK {
        return crate::requests_browser_check::answer(&access, relayed).await;
    }
    let caller = relayed
        .serving
        .and_then(|id| access.callers.of(id))
        .ok_or_else(|| {
            (
                REFUSED,
                format!(
                    "{method}: answered only while the plugin serves an agent's tool call or \
                     the person's view"
                ),
            )
        })?;
    let owner = caller
        .page_owner()
        .map_err(|why| (REFUSED, format!("{method}: {why}")))?;
    let (tab, mut request) =
        BrowserRequest::parse_tabbed(&method, &relayed.params).map_err(code)?;
    match &owner {
        PageOwner::Conversation(_) => {
            if request == BrowserRequest::Pages {
                return Err((
                    REFUSED,
                    format!("{method}: the agents' pages are listed for the person's view only"),
                ));
            }
        }
        PageOwner::Person | PageOwner::Tab(_) => {
            if !(access.person_granted)() {
                return Err((
                    REFUSED,
                    format!(
                        "{method}: plugin {plugin} is not granted the person's page \
                         (permissions.host: [\"browser.person\"]), so its views do not act for \
                         the person"
                    ),
                ));
            }
        }
    }
    if tabs::is_family(&request) {
        return tabs::family(&access, &method, &caller, relayed.serving, request).await;
    }
    let route = tabs::route(&access, &method, &caller, owner, tab.as_deref(), &request).await?;
    let owner = route.owner;
    let page_access = match &route.shared {
        Some(shared) => PageAccess::lent(shared.site.clone(), (access.tell_sites)()),
        None => access_for(&access, &plugin, &method, &owner, &request)?,
    };
    let saving = crate::requests_browser_save::plan((access.folder)(), &request)?;
    let recording =
        crate::requests_browser_record::prepare((access.folder)(), &owner, &mut request)?;
    // Not logged: a failure names the URL, which may carry a token (the dev shell's). The
    // engine is shared: this workspace's setting goes with the call, for a start it causes,
    // and so does the workspace, whose tabs alone the call reaches.
    let program = (access.program)();
    let call = async {
        let ws = access.workspace.as_ref();
        access
            .link
            .source
            .call_for(program, ws, owner, page_access, request)
            .await
            .map_err(|failure| {
                let failure = code(failure);
                crate::requests_browser_record::relativize_failure(recording.as_deref(), failure)
            })
    };
    let mut answer = tabs::revocable(&access, &method, route.shared.as_ref(), call).await?;
    if let BrowserAnswer::Pages(list) = &mut answer {
        // The engine lists every workspace's agent pages: the view keeps its own.
        let mut mine = Vec::with_capacity(list.pages.len());
        for page in std::mem::take(&mut list.pages) {
            if listed_here(&access, &method, &page.conversation).await {
                mine.push(page);
            }
        }
        list.pages = mine;
    }
    if let (Some(plan), BrowserAnswer::Screenshot(shot)) = (saving, &mut answer) {
        crate::requests_browser_save::save(plan, shot).await?;
    }
    if let Some(folder) = recording {
        crate::requests_browser_record::relativize(&folder, &mut answer);
    }
    serde_json::to_value(answer).map_err(|e| (REFUSED, e.to_string()))
}

pub(crate) fn code(failure: BrowserFailure) -> (i64, String) {
    match failure {
        BrowserFailure::Invalid(why) => (INVALID_PARAMS, why),
        BrowserFailure::Failed(why) => (REFUSED, why),
    }
}

#[cfg(test)]
#[path = "requests_browser_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "requests_browser_origin_tests.rs"]
mod origin_tests;

#[cfg(test)]
#[path = "requests_browser_check_tests.rs"]
mod check_tests;

#[cfg(test)]
#[path = "requests_browser_tabs_tests.rs"]
mod tabs_tests;

#[cfg(test)]
#[path = "requests_browser_tabs_card_tests.rs"]
mod tabs_card_tests;

#[cfg(test)]
#[path = "requests_browser_tabs_shared_tests.rs"]
mod tabs_shared_tests;

#[cfg(test)]
#[path = "requests_browser_tabs_loading_tests.rs"]
mod tabs_loading_tests;

#[cfg(test)]
#[path = "requests_browser_workspace_tests.rs"]
mod workspace_tests;

#[cfg(test)]
#[path = "requests_browser_home_tests.rs"]
mod home_tests;
