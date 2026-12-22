//! The `browser.*` requests split by what they act on: the engine and the list of pages
//! (`status`, `pages`, answered without taking the owner's page) or the owner's page (every
//! other one, run one at a time on it). The split is made once, so each side handles only its
//! own requests.

use papote_core::plugin::browser::{
    AuditParams, BrowserRequest, ClickParams, NavigateParams, OpenParams, PressParams, ReadParams,
    RecordStartParams, ResizeParams, ScreenshotParams, TypeParams, WaitForParams, WheelParams,
};

/// A request answered without the owner's page.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Overview {
    /// `browser.status`.
    Status,
    /// `browser.pages`.
    Pages,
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
    History,
    Navigate(NavigateParams),
    RecordStart(RecordStartParams),
    RecordStop,
}

/// `request` as what it acts on.
pub(crate) fn split(request: BrowserRequest) -> Result<OnPage, Overview> {
    Ok(match request {
        BrowserRequest::Status => return Err(Overview::Status),
        BrowserRequest::Pages => return Err(Overview::Pages),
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
        BrowserRequest::History => OnPage::History,
        BrowserRequest::Navigate(p) => OnPage::Navigate(p),
        BrowserRequest::RecordStart(p) => OnPage::RecordStart(p),
        BrowserRequest::RecordStop => OnPage::RecordStop,
    })
}
