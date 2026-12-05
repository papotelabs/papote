//! The pages of one engine, one per owner, and the `browser.*` family answered on them.

use crate::client::CdpClient;
use crate::page::{Page, lock};
use crate::popups::{self, Openers, Watch};
use crate::screencast::Casts;
use crate::service::BrowserService;
use async_trait::async_trait;
use papote_core::plugin::browser::screencast::{PAGE_IN_USE, Screencasts};
use papote_core::plugin::browser::{
    AgentPage, AgentPages, Audit, BROWSER_API, BrowserAnswer, BrowserFailure, BrowserRequest,
    BrowserSource, BrowserStatus, EngineState, LogEntry, Logs, OpenParams, PageAccess, PageOwner,
    ReadAnswer, Resized, Size, Verdict, mark_untrusted,
};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

/// One owner's page, and the size kept for it across pages.
#[derive(Debug, Default)]
struct Slot {
    page: Option<Page>,
    size: Size,
}

impl Slot {
    /// The page, when it is still there.
    fn page(&mut self) -> Result<&mut Page, BrowserFailure> {
        if self.page.as_ref().is_some_and(|p| !p.is_alive()) {
            self.page = None;
            return Err(BrowserFailure::Failed(
                "the page has closed (the browser stopped or the page crashed); `open` it again"
                    .into(),
            ));
        }
        self.page
            .as_mut()
            .ok_or_else(|| BrowserFailure::Failed("no page is open: `open` one first".into()))
    }
}

/// The core's browser: the engine ([`BrowserService`]) and one page per owner on it. Answers
/// the `browser.*` family as the host's [`BrowserSource`]. Calls on one owner's page run one at
/// a time; on different owners' pages, at once. Every call but `status` counts as a use of the
/// engine, pushing its idle stop back; a page does not outlive its engine.
///
/// **Origin rules** (piece 4): each call brings what the page may reach ([`PageAccess`], the
/// host's reading of the rules at that call). An agent's page is guarded from its first
/// request ([`crate::guard`]); an `open` the rules do not allow is refused here too, whatever
/// the host checked; what an agent reads from its page comes marked untrusted.
pub struct Browser {
    service: BrowserService,
    /// The client of the running engine, with that engine's process id and the watch that
    /// closes the windows agents' pages open.
    client: tokio::sync::Mutex<Option<(Option<u32>, CdpClient, Watch)>>,
    /// The agents' pages, whose windows are closed ([`crate::popups`]).
    openers: Openers,
    slots: Mutex<HashMap<PageOwner, Arc<tokio::sync::Mutex<Slot>>>>,
    /// The streams of the pages' frames to the shell (piece 9).
    casts: Arc<Casts>,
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
        Self {
            casts: Arc::new(Casts::new(service.clone())),
            service,
            client: tokio::sync::Mutex::new(None),
            openers: Openers::default(),
            slots: Mutex::new(HashMap::new()),
        }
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
        let slot = lock(&self.slots).remove(owner);
        if let Some(slot) = slot {
            if let Some(page) = slot.lock().await.page.take() {
                self.openers.remove(page.target());
                page.close().await;
            }
        }
        self.casts.tidy(owner);
    }

    /// The client of the running engine, starting the engine (and a client) when needed.
    async fn client(&self) -> Result<CdpClient, BrowserFailure> {
        let info = self
            .service
            .start()
            .await
            .map_err(|e| BrowserFailure::Failed(e.to_string()))?;
        let mut held = self.client.lock().await;
        if let Some((pid, client, _)) = held.as_ref() {
            if *pid == info.pid && !client.is_closed() {
                return Ok(client.clone());
            }
        }
        let client = CdpClient::new(info.cdp);
        let watch = popups::watch(&client, self.openers.clone())
            .await
            .map_err(BrowserFailure::Failed)?;
        *held = Some((info.pid, client.clone(), watch));
        Ok(client)
    }

    /// The folder of `owner`'s screenshots: `person`, or the conversation's id.
    fn screenshots_of(&self, owner: &PageOwner) -> PathBuf {
        let name = match owner {
            PageOwner::Person => "person".to_owned(),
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
                PageOwner::Person => None,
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
            let Ok(page) = slot.page() else { continue };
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
        });
        let slot = lock(&self.slots).get(owner).cloned();
        let mut page = None;
        if let Some(slot) = slot {
            let mut slot = slot.lock().await;
            if let Ok(open) = slot.page() {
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
            match rules.check_open(&params.url) {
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
        let client = self.client().await?;
        let limited = matches!(access, PageAccess::Limited(_));
        let page = match slot.page.take() {
            Some(page)
                if page.is_alive() && page.client.same(&client) && page.limited() == limited =>
            {
                page.set_access(access);
                page
            }
            _ => {
                let cast = self.casts.of(owner);
                let page = Page::create(&client, size, access, cast.clone()).await?;
                if limited {
                    self.openers.add(page.target(), page.log.clone());
                }
                cast.attached(&client, page.session());
                page
            }
        };
        let page = slot.page.insert(page);
        page.open(params, size).await.map(BrowserAnswer::Opened)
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
        if request == BrowserRequest::Status {
            return self.status(&owner).await;
        }
        if request == BrowserRequest::Pages {
            return Ok(BrowserAnswer::Pages(self.agent_pages().await));
        }
        // While the person holds an agent's page (piece 13), its agent waits.
        if matches!(owner, PageOwner::Conversation(_)) && self.casts.is_taken(&owner) {
            return Err(BrowserFailure::Failed(PAGE_IN_USE.into()));
        }
        self.service.touch();
        let slot = self.slot(&owner);
        let mut slot = slot.lock().await;
        let marks = access.marks_content();
        if let Some(page) = slot.page.as_ref() {
            page.set_access(access.clone());
        }
        let answer = match &request {
            BrowserRequest::Status => self.status(&owner).await,
            BrowserRequest::Pages => Ok(BrowserAnswer::Pages(self.agent_pages().await)),
            BrowserRequest::Open(params) => self.open(&owner, &mut slot, access, params).await,
            BrowserRequest::Read(params) => {
                let read = slot.page()?.read(params).await?;
                Ok(BrowserAnswer::Read(marked_if(marks, read, marked_read)))
            }
            BrowserRequest::Logs(_) => {
                let page = slot.page()?;
                let logs = lock(&page.log).logs();
                Ok(BrowserAnswer::Logs(marked_if(marks, logs, marked_logs)))
            }
            BrowserRequest::WaitFor(params) => slot
                .page()?
                .wait_for(params)
                .await
                .map(BrowserAnswer::Waited),
            BrowserRequest::Resize(size) => {
                slot.size = *size;
                if let Ok(page) = slot.page() {
                    page.resize(*size).await?;
                }
                Ok(BrowserAnswer::Resized(Resized { size: *size }))
            }
            BrowserRequest::Click(params) => {
                slot.page()?.click(params).await.map(BrowserAnswer::Clicked)
            }
            BrowserRequest::Type(params) => slot
                .page()?
                .type_text(params)
                .await
                .map(BrowserAnswer::Typed),
            BrowserRequest::Press(params) => {
                slot.page()?.press(params).await.map(BrowserAnswer::Pressed)
            }
            BrowserRequest::Wheel(params) => {
                slot.page()?.wheel(params).await.map(BrowserAnswer::Wheeled)
            }
            BrowserRequest::Screenshot(params) => {
                let folder = self.screenshots_of(&owner);
                slot.page()?
                    .screenshot(params, &folder)
                    .await
                    .map(BrowserAnswer::Screenshot)
            }
            BrowserRequest::History => slot.page()?.history().await.map(BrowserAnswer::History),
            BrowserRequest::Navigate(params) => slot
                .page()?
                .navigate_by(params.action)
                .await
                .map(BrowserAnswer::History),
            BrowserRequest::Audit(params) => {
                let audit = slot.page()?.audit(params).await?;
                Ok(BrowserAnswer::Audit(marked_if(marks, audit, marked_audit)))
            }
        };
        // The call's own time is not idle time.
        self.service.touch();
        answer
    }
}

/// `read`'s text marked untrusted: page content an agent reads ([`mark_untrusted`]).
fn marked_read(mut read: ReadAnswer) -> ReadAnswer {
    read.text = mark_untrusted(&read.text);
    read
}

/// `logs` with each console and exception message marked untrusted. A failed or blocked
/// request's address comes from the page too, but it is an address, and read as one.
fn marked_logs(mut logs: Logs) -> Logs {
    for entry in &mut logs.entries {
        match entry {
            LogEntry::Console { text, .. } | LogEntry::Exception { text, .. } => {
                *text = mark_untrusted(text);
            }
            LogEntry::FailedRequest { .. } | LogEntry::BlockedRequest { .. } => {}
        }
    }
    logs
}

/// `audit` with each failing element's summary marked untrusted: axe's words, but they can
/// quote the page's attribute values.
fn marked_audit(mut audit: Audit) -> Audit {
    for node in audit
        .violations
        .iter_mut()
        .flat_map(|v| v.examples.iter_mut())
    {
        node.summary = mark_untrusted(&node.summary);
    }
    audit
}

/// `value` passed through `mark` when `marks` (the access says what the page shows is to be
/// marked as its content), else as it is.
fn marked_if<T>(marks: bool, value: T, mark: fn(T) -> T) -> T {
    match marks {
        true => mark(value),
        false => value,
    }
}
