//! The `browser.*` requests split by what they act on: the engine and the list of pages
//! (`status`, `pages`, answered without taking the owner's page) or the owner's page (every
//! other one, run one at a time on it). The split is made once, so each side handles only its
//! own requests.

use papote_core::plugin::browser::{
    AuditParams, BrowserRequest, ClickParams, LayoutParams, NavigateParams, OpenParams,
    PressParams, ReadParams, RecordStartParams, ResizeParams, ScreenshotParams, TabNewParams,
    TabParams, TypeParams, WaitForParams, WheelParams,
};

/// What the person does with their tabs.
#[derive(Debug)]
pub(crate) enum TabOp {
    /// `browser.tabs`.
    List,
    /// `browser.tab_new`.
    New(TabNewParams),
    /// `browser.tab_close`.
    Close(TabParams),
    /// `browser.tab_activate`.
    Activate(TabParams),
    /// `browser.tab_duplicate`.
    Duplicate(TabParams),
}

/// A request answered without the owner's page.
#[derive(Debug)]
pub(crate) enum Overview {
    /// `browser.status`.
    Status,
    /// `browser.pages`.
    Pages,
    /// The tabs: [`TabOp`].
    Tabs(TabOp),
    /// A request the host answers (sharing, an agent's access), which never reaches the engine:
    /// its method.
    Host(&'static str),
}

/// A request on the owner's page.
#[derive(Debug)]
pub(crate) enum OnPage {
    Open(OpenParams),
    Read(ReadParams),
    Logs,
    WaitFor(WaitForParams),
    Resize(ResizeParams),
    Click(ClickParams),
    Type(TypeParams),
    Press(PressParams),
    Wheel(WheelParams),
    Screenshot(ScreenshotParams),
    Audit(AuditParams),
    Layout(LayoutParams),
    History,
    Navigate(NavigateParams),
    RecordStart(RecordStartParams),
    RecordStop,
}

impl OnPage {
    /// Whether the request may make the page navigate: an `open`, a `click`, `type` or `press`
    /// (a link, a submit), `back`, `forward` or `reload`. What an agent's call on a shared tab
    /// marks its navigations for ([`crate::disclose`]).
    pub(crate) fn may_navigate(&self) -> bool {
        matches!(
            self,
            Self::Open(_) | Self::Click(_) | Self::Type(_) | Self::Press(_) | Self::Navigate(_)
        )
    }
}

/// `request` as what it acts on.
pub(crate) fn split(request: BrowserRequest) -> Result<OnPage, Overview> {
    Ok(match request {
        BrowserRequest::Status => return Err(Overview::Status),
        BrowserRequest::Pages => return Err(Overview::Pages),
        BrowserRequest::Tabs => return Err(Overview::Tabs(TabOp::List)),
        BrowserRequest::TabNew(p) => return Err(Overview::Tabs(TabOp::New(p))),
        BrowserRequest::TabClose(p) => return Err(Overview::Tabs(TabOp::Close(p))),
        BrowserRequest::TabActivate(p) => return Err(Overview::Tabs(TabOp::Activate(p))),
        BrowserRequest::TabDuplicate(p) => return Err(Overview::Tabs(TabOp::Duplicate(p))),
        request @ (BrowserRequest::Share(_)
        | BrowserRequest::Unshare(_)
        | BrowserRequest::RequestAccess(_)
        | BrowserRequest::Release(_)) => return Err(Overview::Host(request.method())),
        BrowserRequest::Open(p) => OnPage::Open(p),
        BrowserRequest::Read(p) => OnPage::Read(p),
        BrowserRequest::Logs(_) => OnPage::Logs,
        BrowserRequest::WaitFor(p) => OnPage::WaitFor(p),
        BrowserRequest::Resize(p) => OnPage::Resize(p),
        BrowserRequest::Click(p) => OnPage::Click(p),
        BrowserRequest::Type(p) => OnPage::Type(p),
        BrowserRequest::Press(p) => OnPage::Press(p),
        BrowserRequest::Wheel(p) => OnPage::Wheel(p),
        BrowserRequest::Screenshot(p) => OnPage::Screenshot(p),
        BrowserRequest::Audit(p) => OnPage::Audit(p),
        BrowserRequest::Layout(p) => OnPage::Layout(p),
        BrowserRequest::History => OnPage::History,
        BrowserRequest::Navigate(p) => OnPage::Navigate(p),
        BrowserRequest::RecordStart(p) => OnPage::RecordStart(p),
        BrowserRequest::RecordStop => OnPage::RecordStop,
    })
}
