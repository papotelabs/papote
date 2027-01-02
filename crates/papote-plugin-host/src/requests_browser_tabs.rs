//! The tab family of `browser.*` (wiki: Browser plugin redesign), answered by the host because it
//! holds what the engine does not: who the caller is, and the shares ([`TabAccess`]).
//!
//! - **The person's view** (`actsForPerson`) lists, opens, closes, activates and duplicates tabs,
//!   and shares a tab with a conversation or stops ([`BROWSER_SHARE`], [`BROWSER_UNSHARE`]).
//!   The engine is every workspace's: the view lists the person's tabs and the pages of its own
//!   workspace's conversations only, as stored ([`crate::requests_browser_home`]); closing or
//!   duplicating another's page, or sharing a tab with another's conversation, is answered as
//!   for one that does not exist, the engine never asked. Unsharing is not limited: the person
//!   takes their tab back from whoever holds it, and the list names every holder.
//! - **An agent** lists its own page and the tabs shared with it, asks the person for access
//!   ([`BROWSER_REQUEST_ACCESS`], on a card of the `confirm.ask` flow) and releases it.
//! - **An ordinary request naming a `tab`** ([`route`]): a view acts on that person's tab; an
//!   agent on a tab shared with it, checked against its level and the tab's site at each call.
//!   Revoking the share drops a call that is in flight ([`revocable`]).

use crate::callers::Caller;
use crate::requests::Answer;
use crate::requests_browser::{BrowserAccess, code};
use crate::requests_browser_access::request_access;
use crate::requests_browser_home::{is_home, listed_here};
use crate::rpc_codes::{INVALID_PARAMS, REFUSED};
use papote_core::ids::ConversationId;
use papote_core::plugin::browser::{
    AccessLevel, BrowserAnswer, BrowserRequest, PageAccess, PageOwner, Released, TabId, TabInfo,
    TabList, TabRef, nothing_to_duplicate, site_of,
};
use std::collections::HashSet;

/// A tab an agent acts on that is the person's: shared with it.
#[derive(Debug, Clone)]
pub(crate) struct Shared {
    pub conversation: ConversationId,
    pub tab: TabId,
    /// The site the share covers, which the tab was checked to be on for this call: what the
    /// tab logged is answered for it alone.
    pub site: String,
    /// The level the call needs: a share lowered under it while the call runs drops the call
    /// ([`revocable`]).
    pub need: AccessLevel,
}

/// Where an ordinary request goes.
#[derive(Debug)]
pub(crate) struct Route {
    pub owner: PageOwner,
    pub shared: Option<Shared>,
}

/// Whether `request` belongs to the tab family, which the host answers itself.
pub(crate) fn is_family(request: &BrowserRequest) -> bool {
    matches!(
        request,
        BrowserRequest::Tabs
            | BrowserRequest::TabNew(_)
            | BrowserRequest::TabClose(_)
            | BrowserRequest::TabActivate(_)
            | BrowserRequest::TabDuplicate(_)
            | BrowserRequest::Share(_)
            | BrowserRequest::Unshare(_)
            | BrowserRequest::RequestAccess(_)
            | BrowserRequest::Release(_)
    )
}

pub(crate) fn refused(method: &str, why: impl std::fmt::Display) -> (i64, String) {
    (REFUSED, format!("{method}: {why}"))
}

fn invalid(method: &str, why: impl std::fmt::Display) -> (i64, String) {
    (INVALID_PARAMS, format!("{method}: {why}"))
}

/// The person's tab `text` names.
fn person_tab(method: &str, text: &str) -> Result<TabId, (i64, String)> {
    match TabRef::parse(text).map_err(|why| invalid(method, why))? {
        TabRef::Person(id) => Ok(id),
        TabRef::Agent(_) => Err(invalid(
            method,
            format!("{text} is an agent's page, not one of the person's tabs"),
        )),
    }
}

/// The level `request` needs on a shared tab; `Err` for what a shared tab never allows: an
/// `open` keeps the person's size and storage, as `resize` is refused.
fn needed(method: &str, request: &BrowserRequest) -> Result<AccessLevel, (i64, String)> {
    use BrowserRequest as R;
    if let R::Open(params) = request {
        let kept = [
            ("width", params.width.is_some()),
            ("height", params.height.is_some()),
            ("localStorage", !params.local_storage.is_empty()),
        ];
        if let Some((field, _)) = kept.into_iter().find(|(_, given)| *given) {
            return Err(refused(
                method,
                format!(
                    "{field} is not available on the person's tab: it keeps the person's size \
                     and storage; open it without {field}, or in your own page"
                ),
            ));
        }
    }
    match request {
        R::Status
        | R::Read(_)
        | R::Logs(_)
        | R::WaitFor(_)
        | R::Screenshot(_)
        | R::Audit(_)
        | R::Layout(_)
        | R::History => Ok(AccessLevel::Read),
        R::Open(_) | R::Click(_) | R::Type(_) | R::Press(_) | R::Wheel(_) | R::Navigate(_) => {
            Ok(AccessLevel::Control)
        }
        _ => Err(refused(
            method,
            "not available on the person's tab: it is the person's page, with its size and no recording",
        )),
    }
}

/// The address of person tab `tab` now; `None` when the tab is not there.
async fn url_of(access: &BrowserAccess, tab: TabId) -> Result<Option<String>, (i64, String)> {
    let answer = access
        .link
        .source
        .call(
            PageOwner::Tab(tab),
            PageAccess::Unrestricted,
            BrowserRequest::Status,
        )
        .await
        .map_err(code)?;
    Ok(match answer {
        BrowserAnswer::Status(status) => status.page.map(|p| p.url),
        _ => None,
    })
}

/// Chooses the page an ordinary request that names `tab` (or none) acts on.
pub(crate) async fn route(
    access: &BrowserAccess,
    method: &str,
    caller: &Caller,
    owner: PageOwner,
    tab: Option<&str>,
    request: &BrowserRequest,
) -> Result<Route, (i64, String)> {
    let Some(text) = tab else {
        return Ok(Route {
            owner,
            shared: None,
        });
    };
    let named = TabRef::parse(text).map_err(|why| invalid(method, why))?;
    match (caller, named) {
        (Caller::Tool(conversation, _), TabRef::Agent(id)) if &id == conversation => Ok(Route {
            owner,
            shared: None,
        }),
        (Caller::Tool(_, _), TabRef::Agent(id)) => Err(refused(
            method,
            format!(
                "{id} is another conversation's page: an agent acts on its own page and the tabs shared with it"
            ),
        )),
        (Caller::Tool(conversation, _), TabRef::Person(id)) => {
            let need = needed(method, request)?;
            let url = url_of(access, id)
                .await?
                .ok_or_else(|| refused(method, format!("{id} is not open")))?;
            let site = site_of(&url).unwrap_or_default();
            access
                .link
                .origins
                .tabs
                .check(conversation, id, need, &site)
                .map_err(|why| refused(method, why))?;
            if let BrowserRequest::Open(params) = request
                && site_of(&params.url).as_deref() != Some(site.as_str())
            {
                return Err(refused(
                    method,
                    format!(
                        "{id} is shared for {site} only: opening another site ends the access; \
                         open it in your own page"
                    ),
                ));
            }
            Ok(Route {
                owner: PageOwner::Tab(id),
                shared: Some(Shared {
                    conversation: conversation.clone(),
                    tab: id,
                    site,
                    need,
                }),
            })
        }
        (_, TabRef::Person(id)) => Ok(Route {
            owner: PageOwner::Tab(id),
            shared: None,
        }),
        (_, TabRef::Agent(id)) => Err(refused(
            method,
            format!("{id} is an agent's page: the person watches it from its conversation"),
        )),
    }
}

/// Runs `call` for a shared tab, dropping it the moment the share no longer allows it: revoked
/// (the person stopped sharing, the agent released it, its turn or the tab ended), or lowered
/// under the level the call needs.
pub(crate) async fn revocable<T>(
    access: &BrowserAccess,
    method: &str,
    shared: Option<&Shared>,
    call: impl Future<Output = Result<T, (i64, String)>>,
) -> Result<T, (i64, String)> {
    let Some(shared) = shared else {
        return call.await;
    };
    let tabs = &access.link.origins.tabs;
    tokio::select! {
        done = call => done,
        () = tabs.below(&shared.conversation, shared.tab, shared.need) => {
            let tab = shared.tab;
            Err(refused(method, match tabs.level_of(&shared.conversation, tab) {
                Some(_) => format!(
                    "access to {tab} became read only while the call ran: the call was \
                     dropped; call request_access with level control to ask again"
                ),
                None => format!(
                    "access to {tab} was revoked while the call ran: the access ended and \
                     the call was dropped; call request_access to ask again"
                ),
            }))
        }
    }
}

/// The tab list with who each tab is shared with, as `caller` may see it; `mine` are the agent
/// pages of the workspace's conversations, the only ones the person's view keeps.
fn decorate(
    access: &BrowserAccess,
    caller: &Caller,
    mine: &HashSet<ConversationId>,
    mut list: TabList,
) -> TabList {
    let tabs = &access.link.origins.tabs;
    let held = |info: &TabInfo, conversation: &ConversationId| -> Option<AccessLevel> {
        let TabRef::Person(id) = TabRef::parse(&info.id).ok()? else {
            return None;
        };
        let site = site_of(&info.url)?;
        // Only read, never ended here: the list gives a tab busy with a call at the address
        // last read of it, which may be another site than the tab's now. A call's own check,
        // which reads the tab, ends a share of another site.
        tabs.shares_of(id)
            .into_iter()
            .find(|s| &s.conversation == conversation && s.site == site)
            .map(|s| s.level)
    };
    match caller {
        Caller::Tool(conversation, _) => {
            list.tabs.retain_mut(|info| {
                info.active = false;
                info.shares.clear();
                // The person's view draws it; an agent's answers stay as they were.
                info.load_error = None;
                if info.page == PageOwner::Conversation(conversation.clone()) {
                    info.access = Some(AccessLevel::Control);
                    return true;
                }
                info.access = held(info, conversation);
                // Where the tab loads is the agent's to see only on the share's site.
                let on_share = |url: &String| match TabRef::parse(&info.id) {
                    Ok(TabRef::Person(id)) => tabs.covers(conversation, id, url),
                    _ => false,
                };
                info.loading_url = info.loading_url.take().filter(on_share);
                info.access.is_some()
            });
            list.active = None;
        }
        _ => {
            // The engine lists every workspace's agent pages: the view keeps its own.
            list.tabs.retain(|info| match &info.page {
                PageOwner::Conversation(id) => mine.contains(id),
                PageOwner::Person | PageOwner::Tab(_) => true,
            });
            for info in &mut list.tabs {
                if let Ok(TabRef::Person(id)) = TabRef::parse(&info.id) {
                    let site = site_of(&info.url).unwrap_or_default();
                    for share in tabs.shares_of(id) {
                        // Drops the share that went to another site, then reads what is left.
                        let _ = tabs.check(&share.conversation, id, AccessLevel::Read, &site);
                    }
                    info.shares = tabs.shares_of(id);
                }
            }
        }
    }
    list
}

/// The conversations of `list`'s agent pages that are the workspace's, for the person's view
/// (an agent's list keeps its own page by its caller alone). A page whose conversation the store
/// could not place is left out, the rest kept ([`listed_here`]).
async fn own_pages(
    access: &BrowserAccess,
    method: &str,
    caller: &Caller,
    list: &TabList,
) -> HashSet<ConversationId> {
    let mut mine = HashSet::new();
    if matches!(caller, Caller::Tool(..)) {
        return mine;
    }
    for info in &list.tabs {
        if let PageOwner::Conversation(id) = &info.page
            && listed_here(access, method, id).await
        {
            mine.insert(id.clone());
        }
    }
    mine
}

/// The agent page `text` names when it is another workspace's (or nobody's): a view's request
/// on it is answered as on a page that does not exist, without reaching the engine.
async fn foreign_page(
    access: &BrowserAccess,
    method: &str,
    text: &str,
) -> Result<Option<TabRef>, (i64, String)> {
    Ok(match TabRef::parse(text) {
        Ok(TabRef::Agent(id)) if !is_home(access, method, &id).await? => Some(TabRef::Agent(id)),
        _ => None,
    })
}

/// `answer`, a tab list decorated as `caller` may see it.
async fn listed(
    access: &BrowserAccess,
    method: &str,
    caller: &Caller,
    answer: BrowserAnswer,
) -> Answer {
    match answer {
        BrowserAnswer::Tabs(list) => {
            let mine = own_pages(access, method, caller, &list).await;
            to_value(BrowserAnswer::Tabs(decorate(access, caller, &mine, list)))
        }
        other => to_value(other),
    }
}

fn to_value(answer: BrowserAnswer) -> Answer {
    serde_json::to_value(answer).map_err(|e| (REFUSED, e.to_string()))
}

/// A conversation a view may not share a tab with: one that does not exist, or of another
/// workspace, answered alike.
fn no_conversation(method: &str, conversation: &ConversationId) -> (i64, String) {
    refused(method, format!("conversation {conversation} is not found"))
}

/// Answers a request of the tab family.
pub(crate) async fn family(
    access: &BrowserAccess,
    method: &str,
    caller: &Caller,
    serving: Option<u64>,
    request: BrowserRequest,
) -> Answer {
    let tabs = &access.link.origins.tabs;
    let source = &access.link.source;
    // A new tab or a copy may start the engine: with this workspace's `browser` setting.
    let engine = |request: BrowserRequest| async move {
        let program = (access.program)();
        source
            .call_for(
                program,
                PageOwner::Person,
                PageAccess::Unrestricted,
                request,
            )
            .await
            .map_err(code)
    };
    let list = |answer: BrowserAnswer| listed(access, method, caller, answer);
    let person_only = || match caller {
        Caller::Person => Ok(()),
        _ => Err(refused(method, "only the person's view manages tabs")),
    };
    let agent = || match caller {
        Caller::Tool(conversation, _) => Ok(conversation.clone()),
        _ => Err(refused(method, "only an agent asks for access to a tab")),
    };
    match request {
        BrowserRequest::Tabs => list(engine(BrowserRequest::Tabs).await?).await,
        BrowserRequest::TabNew(_) => {
            person_only()?;
            to_value(engine(request).await?)
        }
        BrowserRequest::TabDuplicate(ref params) => {
            person_only()?;
            // Another workspace's page has, for this view, no address: as one closed.
            if let Some(foreign) = foreign_page(access, method, &params.tab).await? {
                return Err(code(nothing_to_duplicate(&foreign)));
            }
            to_value(engine(request).await?)
        }
        // The engine activates no agent's page, whoever's: it answers them all alike.
        BrowserRequest::TabActivate(_) => {
            person_only()?;
            list(engine(request).await?).await
        }
        BrowserRequest::TabClose(ref params) => {
            person_only()?;
            // Another workspace's page stays open: closed already, as far as this view knows.
            if foreign_page(access, method, &params.tab).await?.is_some() {
                return list(engine(BrowserRequest::Tabs).await?).await;
            }
            if let Ok(TabRef::Person(id)) = TabRef::parse(&params.tab) {
                tabs.forget_tab(id);
            }
            list(engine(request).await?).await
        }
        BrowserRequest::Share(params) => {
            person_only()?;
            let id = person_tab(method, &params.tab)?;
            // Lent only to a conversation of this workspace: another's is one that does not
            // exist. (Taking a share away is not limited: see `Unshare`.)
            if !is_home(access, method, &params.conversation).await? {
                return Err(no_conversation(method, &params.conversation));
            }
            let site = shareable_site(access, method, id).await?;
            tabs.share(
                id,
                &params.conversation,
                params.level,
                &site,
                params.duration,
            )
            .map_err(|why| refused(method, why))?;
            list(engine(BrowserRequest::Tabs).await?).await
        }
        // Any share of the person's tab, whoever's conversation holds it: the person always
        // takes their tab back.
        BrowserRequest::Unshare(params) => {
            person_only()?;
            let id = person_tab(method, &params.tab)?;
            tabs.unshare(id, params.conversation.as_ref());
            list(engine(BrowserRequest::Tabs).await?).await
        }
        BrowserRequest::Release(params) => {
            let conversation = agent()?;
            let tab = match params.tab.as_deref() {
                Some(text) => Some(person_tab(method, text)?),
                None => None,
            };
            let released = tabs.release(&conversation, tab);
            to_value(BrowserAnswer::Released(Released {
                released: released.iter().map(ToString::to_string).collect(),
            }))
        }
        BrowserRequest::RequestAccess(params) => {
            let conversation = agent()?;
            let id = person_tab(method, &params.tab)?;
            let level = params.level;
            let granted = request_access(
                access,
                method,
                serving,
                &conversation,
                id,
                level,
                &params.reason,
            )
            .await?;
            to_value(BrowserAnswer::Access(granted))
        }
        _ => Err(refused(method, "not a tab request")),
    }
}

/// The site tab `id` is on, if it can be shared.
pub(crate) async fn shareable_site(
    access: &BrowserAccess,
    method: &str,
    id: TabId,
) -> Result<String, (i64, String)> {
    let url = url_of(access, id)
        .await?
        .ok_or_else(|| refused(method, format!("{id} is not open")))?;
    site_of(&url).ok_or_else(|| {
        refused(
            method,
            format!("{id} is not on an http or https page, so it cannot be shared"),
        )
    })
}
