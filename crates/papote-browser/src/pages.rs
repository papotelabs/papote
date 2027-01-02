//! The pages of one engine, one per owner, and the `browser.*` family answered on them.

use crate::check;
use crate::client::CdpClient;
use crate::disguise::Disguise;
use crate::on_page::{self, OnPage, Overview};
use crate::page::{Page, lock};
use crate::page_idle::{self, Slots, Sweep, Sweeper};
use crate::popups::{self, Openers, Watch};
use crate::profile::TEMPORARY_PROFILE_NOTICE;
use crate::record::Films;
use crate::resolve::{Lookup, Resolver, system_lookup, unresolved};
use crate::screencast::Casts;
use crate::service::BrowserService;
use crate::site_watch;
use crate::slot::Slot;
use crate::tabs::Tabs;
use async_trait::async_trait;
use papote_core::ids::WorkspaceSlug;
use papote_core::plugin::browser::screencast::Screencasts;
use papote_core::plugin::browser::{
    BROWSER_API, BrowserAnswer, BrowserFailure, BrowserRequest, BrowserSource, BrowserStatus,
    CheckParams, Checked, EngineState, OpenParams, OriginRules, PageAccess, PageOwner, Size, TabId,
    Verdict,
};
use std::path::PathBuf;
use std::sync::Arc;

/// The core's browser: the engine ([`BrowserService`]) and one page per owner on it. Answers
/// the `browser.*` family as the host's [`BrowserSource`]. Calls on one owner's page run one at
/// a time; on different owners' pages, at once. Every call but `status` counts as a use of the
/// engine, pushing its idle stop back; a page does not outlive its engine. Every call of a
/// conversation on its page counts as a use of that page, which closes after
/// [`crate::PAGE_IDLE`] without one ([`crate::page_idle`]).
///
/// **Origin rules** (piece 4): each call brings what the page may reach ([`PageAccess`], the
/// host's reading of the rules at that call). An agent's page is guarded from its first
/// request ([`crate::guard`]); an `open` the rules do not allow is refused here too, whatever
/// the host checked; the name of an agent's `open` and of its page's requests is resolved and
/// refused when it leads to the person's network ([`crate::resolve`]); what an agent reads
/// from its page comes marked untrusted.
pub struct Browser {
    pub(crate) service: BrowserService,
    /// The client of the running engine and what runs with it.
    client: tokio::sync::Mutex<Option<Connection>>,
    /// The agents' pages, whose windows are closed ([`crate::popups`]).
    pub(crate) openers: Openers,
    pub(crate) slots: Slots,
    /// The streams of the pages' frames to the shell (piece 9).
    pub(crate) casts: Arc<Casts>,
    /// The videos of the pages ([`crate::record`]).
    pub(crate) films: Films,
    /// Resolves the names agents' pages reach, shared by every page.
    resolver: Resolver,
    /// The person's tabs ([`crate::tabs`]): which exist, whose workspace each is, in order, and
    /// each workspace's active one.
    pub(crate) tabs: Arc<Tabs>,
}

/// The client of a running engine, with that engine's process id, the watch that closes the
/// windows agents' pages open and the sweep that closes idle conversations' pages. Both end
/// when it is dropped.
struct Connection {
    pid: Option<u32>,
    /// Whether that engine runs on a temporary profile, which each `open` on it says.
    temporary_profile: bool,
    client: CdpClient,
    _watch: Watch,
    _sweep: Sweeper,
}

impl std::fmt::Debug for Browser {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Browser")
            .field("service", &self.service)
            .finish_non_exhaustive()
    }
}

impl Browser {
    /// The pages of `service`'s engine.
    pub fn new(service: BrowserService) -> Self {
        let tabs = Arc::new(Tabs::default());
        let slots = Slots::default();
        Self {
            casts: Arc::new(Casts::new(service.clone(), tabs.clone(), slots.clone())),
            films: Films::default(),
            service,
            client: tokio::sync::Mutex::new(None),
            openers: Openers::default(),
            slots,
            resolver: Resolver::new(system_lookup()),
            tabs,
        }
    }

    /// The same, resolving names with `lookup` instead of the OS's: for tests, which cannot
    /// make a public name lead to a private address otherwise.
    pub fn with_lookup(mut self, lookup: Lookup) -> Self {
        self.resolver = Resolver::new(lookup);
        self
    }

    /// The engine.
    pub fn service(&self) -> &BrowserService {
        &self.service
    }

    /// The streams of the pages' frames, for the server's `screencast.*` methods (piece 9).
    /// A stream follows its owner's page: opened, replaced, closed, opened again.
    pub fn screencasts(&self) -> Arc<dyn Screencasts> {
        self.casts.clone()
    }

    /// How many size changes of a viewer's box hold a tab's slot now, waiting for the browser to
    /// resize a loading page (at most [`crate::ops::PERSON_SETTLE`] each). For a test that must
    /// know the slot is held before it measures calls that must not wait on it.
    #[doc(hidden)]
    pub fn resizing(&self) -> usize {
        self.casts.resizing()
    }

    /// Closes `owner`'s page and forgets its size: its conversation ended. Nothing when it has
    /// none.
    pub async fn close(&self, owner: &PageOwner) {
        // Its video is saved first, while its page still casts.
        self.films.close(owner).await;
        let slot = lock(&self.slots).remove(owner);
        if let Some(slot) = slot
            && let Some(page) = slot.lock().await.page.take()
        {
            self.openers.remove(page.target());
            page.close().await;
        }
        self.casts.tidy(owner);
        self.tabs.forget(owner);
    }

    /// The client of the running engine, starting the engine (and a client) when needed, and
    /// whether that engine runs on a temporary profile.
    async fn client(&self) -> Result<(CdpClient, bool), BrowserFailure> {
        let info = self
            .service
            .start()
            .await
            .map_err(|e| BrowserFailure::Failed(e.to_string()))?;
        let mut held = self.client.lock().await;
        if let Some(held) = held.as_ref()
            && held.pid == info.pid
            && !held.client.is_closed()
        {
            return Ok((held.client.clone(), held.temporary_profile));
        }
        let disguise = Disguise::new(&info.user_agent, &info.product).map(Arc::new);
        let client = CdpClient::new(info.cdp).with_disguise(disguise.clone());
        // A new engine: the pages of the one before are gone with it. What was kept for them
        // goes now, not when each owner next calls (which an idle conversation never does).
        self.openers.clear();
        self.drop_dead_pages();
        let watch = popups::watch(&client, self.openers.clone(), disguise)
            .await
            .map_err(BrowserFailure::Failed)?;
        let sweep = Sweep {
            slots: self.slots.clone(),
            casts: self.casts.clone(),
            openers: self.openers.clone(),
            idle: self.service.config().page_idle,
        };
        *held = Some(Connection {
            pid: info.pid,
            temporary_profile: info.temporary_profile,
            client: client.clone(),
            _watch: watch,
            _sweep: page_idle::spawn(sweep, client.clone()),
        });
        Ok((client, info.temporary_profile))
    }

    /// Lets go of every page whose engine is gone (an idle stop, a crash), with its log; the
    /// slot keeps its size, and its next call still says the page closed. A slot busy with a
    /// call is left to that call, which finds its page dead itself.
    fn drop_dead_pages(&self) {
        let slots: Vec<_> = lock(&self.slots).values().cloned().collect();
        for slot in slots {
            if let Ok(mut slot) = slot.try_lock() {
                slot.drop_dead();
            }
        }
    }

    /// The folder of `owner`'s screenshots: `person`, or the conversation's id.
    pub(crate) fn screenshots_of(&self, owner: &PageOwner) -> PathBuf {
        let name = match owner {
            PageOwner::Person => "person".to_owned(),
            PageOwner::Tab(TabId(n)) => format!("tab-{n}"),
            PageOwner::Conversation(id) => id.to_string(),
        };
        self.service.config().screenshots.join(name)
    }

    pub(crate) fn slot(&self, owner: &PageOwner) -> Arc<tokio::sync::Mutex<Slot>> {
        lock(&self.slots).entry(owner.clone()).or_default().clone()
    }

    /// The engine and `owner`'s page now. On a tab lent for `shared`, a page on another site is
    /// refused rather than named ([`crate::site_watch`]).
    async fn status(
        &self,
        owner: &PageOwner,
        shared: Option<&str>,
    ) -> Result<BrowserAnswer, BrowserFailure> {
        let engine = self.service.running().await.map(|info| EngineState {
            browser: info.browser.name,
            product: info.product,
            temporary_profile: info.temporary_profile,
        });
        let slot = lock(&self.slots).get(owner).cloned();
        let mut page = None;
        if let Some(slot) = slot {
            let mut slot = slot.lock().await;
            slot.touch();
            if let Some(open) = slot.open_page() {
                page = open.place_now().await.ok();
            }
        }
        if let (Some(site), Some(place)) = (shared, &page) {
            site_watch::on(site, &place.url)?;
        }
        Ok(BrowserAnswer::Status(BrowserStatus {
            api: BROWSER_API,
            engine,
            page,
        }))
    }

    pub(crate) async fn open(
        &self,
        owner: &PageOwner,
        slot: &mut Slot,
        access: PageAccess,
        params: &OpenParams,
    ) -> Result<BrowserAnswer, BrowserFailure> {
        if let PageAccess::Limited(rules) = &access {
            let resolved = match rules.name_to_resolve(&params.url) {
                Some(name) => self
                    .resolver
                    .resolve(&name)
                    .await
                    .map_err(|why| BrowserFailure::Failed(unresolved(&name, &why)))?,
                None => Vec::new(),
            };
            match rules.check_open_resolved(&params.url, &resolved) {
                Verdict::Allowed => {}
                Verdict::Refused(why) => return Err(BrowserFailure::Failed(why)),
                Verdict::Ask(host) => {
                    return Err(BrowserFailure::Failed(format!(
                        "{host} needs the person's go-ahead before an agent's page opens it"
                    )));
                }
            }
        }
        // A tab lent to an agent keeps the person's size and storage, as its host says too.
        let sized = params.width.is_some() || params.height.is_some();
        if access.shared_site().is_some() && (sized || !params.local_storage.is_empty()) {
            return Err(BrowserFailure::Invalid(
                "width, height and localStorage are not available on the person's tab: it \
                 keeps the person's size and storage"
                    .into(),
            ));
        }
        let size = Size {
            width: params.width.unwrap_or(slot.size.width),
            height: params.height.unwrap_or(slot.size.height),
        };
        slot.size = size;
        let (client, temporary_profile) = self.client().await?;
        let limited = matches!(access, PageAccess::Limited(_));
        let page = match slot.page.take() {
            Some(page)
                if page.is_alive() && page.client.same(&client) && page.limited() == limited =>
            {
                page.set_access(access);
                page
            }
            old => {
                // The page replaced: its windows are no longer watched, and its log goes with
                // it rather than stay behind in `openers`.
                if let Some(old) = old {
                    self.openers.remove(old.target());
                    if old.is_alive() {
                        old.close().await;
                    }
                }
                let cast = self.casts.of(owner);
                let page = Page::create(&client, size, access, cast.clone(), self.resolver.clone())
                    .await?;
                if limited {
                    self.openers.add(page.target(), page.log.clone());
                }
                cast.attached(&client, page.session());
                page
            }
        };
        slot.closed = None;
        let page = slot.page.insert(page);
        let mut opened = page.open(params, size).await?;
        // Said at each open: the agent and the person would else take the page for one of the
        // shared profile, signed in where the person signed in.
        opened.notice = temporary_profile.then(|| TEMPORARY_PROFILE_NOTICE.to_owned());
        Ok(BrowserAnswer::Opened(opened))
    }
}

impl Browser {
    /// Does `request` on `owner`'s page for a caller of workspace `ws` ([`crate::tabs`]): the
    /// person's tabs it sees, the alias of the active tab and a tab it names are `ws`'s own.
    async fn call_in(
        &self,
        ws: Option<&WorkspaceSlug>,
        owner: PageOwner,
        access: PageAccess,
        request: BrowserRequest,
    ) -> Result<BrowserAnswer, BrowserFailure> {
        match on_page::split(request) {
            Err(Overview::Status) => {
                let owner = self.tabs.resolve(ws, &owner, false)?;
                self.status(&owner, access.shared_site()).await
            }
            Err(Overview::Pages) => Ok(BrowserAnswer::Pages(self.agent_pages().await)),
            Err(Overview::Tabs(op)) => self.tab_op(ws, op).await,
            Err(Overview::Host(method)) => Err(BrowserFailure::Invalid(format!(
                "{method} is answered by the host, not the engine"
            ))),
            Ok(request) => {
                // The person's page is the workspace's active tab; an `open` with none makes
                // its first.
                let opening = matches!(request, OnPage::Open(_));
                let owner = self.tabs.resolve(ws, &owner, opening)?;
                self.on_page(owner, access, request).await
            }
        }
    }
}

#[async_trait]
impl BrowserSource for Browser {
    async fn call(
        &self,
        owner: PageOwner,
        access: PageAccess,
        request: BrowserRequest,
    ) -> Result<BrowserAnswer, BrowserFailure> {
        self.call_in(None, owner, access, request).await
    }

    /// The call for `workspace`'s tabs, with `program` as what a start of the engine during it
    /// runs ([`BrowserService::with_program`]).
    async fn call_for(
        &self,
        program: Option<PathBuf>,
        workspace: Option<&WorkspaceSlug>,
        owner: PageOwner,
        access: PageAccess,
        request: BrowserRequest,
    ) -> Result<BrowserAnswer, BrowserFailure> {
        let call = self.call_in(workspace, owner, access, request);
        self.service.with_program(program, call).await
    }

    async fn check_for(
        &self,
        program: Option<PathBuf>,
        rules: OriginRules,
        params: CheckParams,
    ) -> Result<Checked, BrowserFailure> {
        let check = self.check(rules, params);
        self.service.with_program(program, check).await
    }

    async fn adopt(&self, owner: &PageOwner, workspace: Option<&WorkspaceSlug>) -> Option<TabId> {
        self.adopt_page(owner, workspace).await
    }

    async fn close(&self, owner: &PageOwner) {
        Browser::close(self, owner).await;
    }

    async fn close_workspace(&self, workspace: &WorkspaceSlug) -> Vec<TabId> {
        self.close_tabs_of(workspace).await
    }

    /// In a throwaway page ([`crate::check`]), the engine's start included in the deadline.
    async fn check(
        &self,
        rules: OriginRules,
        params: CheckParams,
    ) -> Result<Checked, BrowserFailure> {
        let timeout = params.timeout();
        let checked = async {
            check::allowed(&self.resolver, &rules, &params.url).await?;
            let (client, _) = self.client().await?;
            let (service, openers, resolver) = (&self.service, &self.openers, &self.resolver);
            let engine = check::Engine {
                client: &client,
                service,
                openers,
                resolver,
            };
            let answer = check::run(engine, rules, &params).await;
            // The check's own time is not idle time.
            self.service.touch();
            answer
        };
        tokio::time::timeout(timeout, checked)
            .await
            .map_err(|_| check::too_long(&params.url, timeout))?
    }
}
