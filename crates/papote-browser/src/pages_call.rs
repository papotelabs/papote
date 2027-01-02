//! One call on an owner's page ([`Browser::on_page`]): the slot held for the call's length, the
//! request run on the page, and for a person's tab lent to an agent the site checked around
//! it ([`crate::site_watch`]).

use crate::marked::{marked_audit, marked_if, marked_layout, marked_logs, marked_read};
use crate::on_page::OnPage;
use crate::page::lock;
use crate::pages::Browser;
use crate::site_watch;
use crate::slot::Slot;
use papote_core::plugin::browser::screencast::PAGE_IN_USE;
use papote_core::plugin::browser::{BrowserAnswer, BrowserFailure, PageAccess, PageOwner, Resized};

impl Browser {
    /// Runs `request` on `owner`'s page, one call at a time on it. On a tab lent to an agent
    /// ([`PageAccess::shared_site`]), the tab must be on the shared site before the act and
    /// stay on it throughout, else the call does not run or its answer is dropped.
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
        if let Some(page) = slot.page.as_ref() {
            page.set_access(access.clone());
        }
        // A page gone is told by the request itself, as on any page.
        let shared = access.shared_site().map(str::to_owned);
        if let (Some(site), Some(page)) = (&shared, slot.page.as_ref().filter(|p| p.is_alive())) {
            site_watch::before(page, site).await?;
        }
        // On a tab lent to the agent, what it navigates to tells the site an agent asked.
        let _agent_call = match slot.page.as_ref() {
            Some(page) if request.may_navigate() => page.agent_acts(&access).await,
            _ => None,
        };
        let answer = self.act(&owner, &mut slot, access, &request).await;
        let answer = match (&shared, slot.page.as_ref().filter(|p| p.is_alive())) {
            (Some(site), Some(page)) => site_watch::after(page, site, answer).await,
            _ => answer,
        };
        // The call's own time is not idle time, for the engine nor for the page.
        self.service.touch();
        slot.touch();
        answer
    }

    /// What `request` does on the page of `slot`.
    async fn act(
        &self,
        owner: &PageOwner,
        slot: &mut Slot,
        access: PageAccess,
        request: &OnPage,
    ) -> Result<BrowserAnswer, BrowserFailure> {
        let marks = access.marks_content();
        match request {
            OnPage::Open(params) => self.open(owner, slot, access, params).await,
            OnPage::Read(params) => {
                let read = slot.page()?.read(params).await?;
                Ok(BrowserAnswer::Read(marked_if(marks, read, marked_read)))
            }
            OnPage::Logs => {
                let page = slot.page()?;
                // A shared tab: the entries of the site shared alone.
                let logs = lock(&page.log).logs_in(access.shared_site());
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
                let folder = self.screenshots_of(owner);
                slot.page()?
                    .screenshot(params, &folder)
                    .await
                    .map(BrowserAnswer::Screenshot)
            }
            OnPage::RecordStart(params) => {
                let client = slot.page()?.client.clone();
                let films = &self.films;
                let started = films.start(owner, &client, &self.casts, params).await;
                started.map(BrowserAnswer::RecordStarted)
            }
            OnPage::RecordStop => self.films.stop(owner).await.map(BrowserAnswer::Recorded),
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
        }
    }
}
