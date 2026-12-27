//! The pages of one engine, one per owner, and the `browser.*` family answered on them.

use crate::check;
use crate::client::CdpClient;
use crate::disguise::Disguise;
use crate::marked::{marked_audit, marked_if, marked_layout, marked_logs, marked_read};
use crate::on_page::{self, OnPage, Overview};
use crate::page::{Page, lock};
use crate::page_idle::{self, Slots, Sweep, Sweeper};
use crate::popups::{self, Openers, Watch};
use crate::profile::TEMPORARY_PROFILE_NOTICE;
use crate::record::Films;
use crate::resolve::{Lookup, Resolver, system_lookup, unresolved};
use crate::screencast::Casts;
use crate::service::BrowserService;
use crate::slot::Slot;
use crate::tabs::Tabs;
use async_trait::async_trait;
use papote_core::plugin::browser::screencast::{PAGE_IN_USE, Screencasts};
use papote_core::plugin::browser::{
    AgentPage, AgentPages, BROWSER_API, BrowserAnswer, BrowserFailure, BrowserRequest,
    BrowserSource, BrowserStatus, CheckParams, Checked, EngineState, OpenParams, OriginRules,
    PageAccess, PageOwner, Resized, Size, TabId, Verdict,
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
    service: BrowserService,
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
    /// The person's tabs ([`crate::tabs`]): which exist, in order, and the active one.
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
    fn screenshots_of(&self, owner: &PageOwner) -> PathBuf {
        let name = match owner {
            PageOwner::Person => "person".to_owned(),
            PageOwner::Tab(TabId(n)) => format!("tab-{n}"),
            PageOwner::Conversation(id) => id.to_string(),
        };
        self.service.config().screenshots.join(name)
    }

    fn slot(&self, owner: &PageOwner) -> Arc<tokio::sync::Mutex<Slot>> {
        lock(&self.slots).entry(owner.clone()).or_default().clone()
    }

    /// Every conversation's open page, by conversation id (piece 13). A page busy with its
    /// agent's call is listed without waiting for it, its address unknown (empty) meanwhile;
    /// the address is read from the browser's history, which answers while a page loads.
    /// Every conversation's: the host keeps those of the asking workspace.
    async fn agent_pages(&self) -> AgentPages {
        let slots: Vec<_> = lock(&self.slots)
            .iter()
            .filter_map(|(owner, slot)| match owner {
                PageOwner::Conversation(id) => Some((id.clone(), slot.clone())),
                PageOwner::Person | PageOwner::Tab(_) => None,
            })
            .collect();
        let mut pages = Vec::new();
        for (conversation, slot) in slots {
            let Ok(mut slot) = slot.try_lock() else {
                pages.push(AgentPage {
                    conversation,
                    url: String::new(),
                    title: String::new(),
                });
                continue;
            };
            let Some(page) = slot.open_page() else {
                continue;
            };
            let (url, title) = match page.history().await {
                Ok(h) => (h.url, h.title),
                Err(_) => (String::new(), String::new()),
            };
            pages.push(AgentPage {
                conversation,
                url,
                title,
            });
        }
        pages.sort_by(|a, b| a.conversation.to_string().cmp(&b.conversation.to_string()));
        AgentPages { pages }
    }

    async fn status(&self, owner: &PageOwner) -> Result<BrowserAnswer, BrowserFailure> {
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
                page = open.place().await.ok();
            }
        }
        Ok(BrowserAnswer::Status(BrowserStatus {
            api: BROWSER_API,
            engine,
            page,
        }))
    }

    async fn open(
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

#[async_trait]
impl BrowserSource for Browser {
    async fn call(
        &self,
        owner: PageOwner,
        access: PageAccess,
        request: BrowserRequest,
    ) -> Result<BrowserAnswer, BrowserFailure> {
        match on_page::split(request) {
            Err(Overview::Status) => {
                let owner = self.tabs.resolve(&owner, false);
                self.status(&owner).await
            }
            Err(Overview::Pages) => Ok(BrowserAnswer::Pages(self.agent_pages().await)),
            Err(Overview::Tabs(op)) => self.tab_op(op).await,
            Err(Overview::Host(method)) => Err(BrowserFailure::Invalid(format!(
                "{method} is answered by the host, not the engine"
            ))),
            Ok(request) => {
                // The person's page is their active tab; an `open` with none makes the first.
                let owner = self
                    .tabs
                    .resolve(&owner, matches!(request, OnPage::Open(_)));
                self.on_page(owner, access, request).await
            }
        }
    }

    async fn adopt(&self, owner: &PageOwner) -> Option<TabId> {
        self.adopt_page(owner).await
    }

    async fn close(&self, owner: &PageOwner) {
        Browser::close(self, owner).await;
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

impl Browser {
    /// Runs `request` on `owner`'s page, one call at a time on it.
    pub(crate) async fn on_page(
        &self,
        owner: PageOwner,
        access: PageAccess,
        request: OnPage,
    ) -> Result<BrowserAnswer, BrowserFailure> {
        // While the person holds an agent's page (piece 13), its agent waits.
        if matches!(owner, PageOwner::Conversation(_)) && self.casts.is_taken(&owner) {
            return Err(BrowserFailure::Failed(PAGE_IN_USE.into()));
        }
        self.service.touch();
        let slot = self.slot(&owner);
        let mut slot = slot.lock().await;
        slot.touch();
        let marks = access.marks_content();
        if let Some(page) = slot.page.as_ref() {
            page.set_access(access.clone());
        }
        // On a tab lent to the agent, what it navigates to tells the site an agent asked.
        let _agent_call = match slot.page.as_ref() {
            Some(page) if request.may_navigate() => page.agent_acts(&access).await,
            _ => None,
        };
        let answer = match &request {
            OnPage::Open(params) => self.open(&owner, &mut slot, access, params).await,
            OnPage::Read(params) => {
                let read = slot.page()?.read(params).await?;
                Ok(BrowserAnswer::Read(marked_if(marks, read, marked_read)))
            }
            OnPage::Logs => {
                let page = slot.page()?;
                let logs = lock(&page.log).logs();
                Ok(BrowserAnswer::Logs(marked_if(marks, logs, marked_logs)))
            }
            OnPage::WaitFor(params) => slot
                .page()?
                .wait_for(params)
                .await
                .map(BrowserAnswer::Waited),
            OnPage::Resize(size) => {
                slot.size = *size;
                if let Ok(page) = slot.page() {
                    page.resize(*size).await?;
                }
                Ok(BrowserAnswer::Resized(Resized { size: *size }))
            }
            OnPage::Click(params) => slot.page()?.click(params).await.map(BrowserAnswer::Clicked),
            OnPage::Type(params) => slot
                .page()?
                .type_text(params)
                .await
                .map(BrowserAnswer::Typed),
            OnPage::Press(params) => slot.page()?.press(params).await.map(BrowserAnswer::Pressed),
            OnPage::Wheel(params) => slot.page()?.wheel(params).await.map(BrowserAnswer::Wheeled),
            OnPage::Screenshot(params) => {
                let folder = self.screenshots_of(&owner);
                slot.page()?
                    .screenshot(params, &folder)
                    .await
                    .map(BrowserAnswer::Screenshot)
            }
            OnPage::RecordStart(params) => {
                let client = slot.page()?.client.clone();
                let films = &self.films;
                let started = films.start(&owner, &client, &self.casts, params).await;
                started.map(BrowserAnswer::RecordStarted)
            }
            OnPage::RecordStop => self.films.stop(&owner).await.map(BrowserAnswer::Recorded),
            OnPage::History => slot.page()?.history().await.map(BrowserAnswer::History),
            OnPage::Navigate(params) => slot
                .page()?
                .navigate_by(params.action)
                .await
                .map(BrowserAnswer::History),
            OnPage::Audit(params) => {
                let audit = slot.page()?.audit(params).await?;
                Ok(BrowserAnswer::Audit(marked_if(marks, audit, marked_audit)))
            }
            OnPage::Layout(params) => {
                let layout = slot.page()?.layout(params).await?;
                Ok(BrowserAnswer::Layout(marked_if(
                    marks,
                    layout,
                    marked_layout,
                )))
            }
        };
        // The call's own time is not idle time, for the engine nor for the page.
        self.service.touch();
        slot.touch();
        answer
    }
}
