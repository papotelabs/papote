//! `browser.check` on the engine: a throwaway page, made for one check and closed after it,
//! owned by nobody. It is in no owner's slot, so the person's page and the agents' pages are
//! never touched, the idle sweep never sees it, and no stream shows it. It is guarded as an
//! agent's approved page is ([`crate::guard`]), its windows closed as an agent's are
//! ([`crate::popups`]), and closed when the check ends, fails, or is dropped at its deadline
//! ([`Throwaway`]). The thumbnail stays in memory: nothing is saved.

use crate::capture::{Region, Wanted, encode_within};
use crate::client::CdpClient;
use crate::page::Page;
use crate::popups::Openers;
use crate::resolve::{Resolver, unresolved};
use crate::screencast::Cast;
use crate::service::BrowserService;
use papote_core::attachment::{ImageLimits, check_image};
use papote_core::plugin::browser::{
    BrowserFailure, CheckParams, Checked, OpenParams, OriginRules, PageAccess, Size,
    THUMBNAIL_MAX_SIDE, Thumbnail, Verdict, check_url,
};
use std::time::Duration;
use tokio::time::Instant;

/// Whether the check may load `url` under `rules`: its text ([`check_url`]), then the addresses
/// its name resolves to, as an agent's `open` is judged. Any host the rules would ask about is
/// refused: a check never waits for the person.
pub(crate) async fn allowed(
    resolver: &Resolver,
    rules: &OriginRules,
    url: &str,
) -> Result<(), BrowserFailure> {
    check_url(rules, url).map_err(BrowserFailure::Failed)?;
    let resolved = match rules.name_to_resolve(url) {
        Some(name) => resolver
            .resolve(&name)
            .await
            .map_err(|why| BrowserFailure::Failed(unresolved(&name, &why)))?,
        None => Vec::new(),
    };
    match rules.check_open_resolved(url, &resolved) {
        Verdict::Allowed => Ok(()),
        Verdict::Refused(why) => Err(BrowserFailure::Failed(why)),
        Verdict::Ask(host) => Err(BrowserFailure::Failed(format!(
            "{host} is not checked: it is neither local nor listed in allowedHosts"
        ))),
    }
}

/// The failure of a check that ran past `timeout`.
pub(crate) fn too_long(url: &str, timeout: Duration) -> BrowserFailure {
    BrowserFailure::Failed(format!(
        "{url} did not answer within {} ms",
        timeout.as_millis()
    ))
}

/// What a check runs on.
pub(crate) struct Engine<'a> {
    pub(crate) client: &'a CdpClient,
    pub(crate) service: &'a BrowserService,
    pub(crate) openers: &'a Openers,
    pub(crate) resolver: &'a Resolver,
}

/// Loads `params.url` in a new page held to `rules`, answers what it found, and closes it.
/// The caller judged the URL ([`allowed`]) and bounds the call.
pub(crate) async fn run(
    engine: Engine<'_>,
    rules: OriginRules,
    params: &CheckParams,
) -> Result<Checked, BrowserFailure> {
    let size = Size::default();
    let cast = Cast::new(engine.service.clone());
    // A check is the person's, not an agent's: it never tells the site it is one.
    let access = PageAccess::Limited(rules.with_tell_sites(false));
    let page = Page::create(engine.client, size, access, cast, engine.resolver.clone()).await?;
    engine.openers.add(page.target(), page.log.clone());
    let mut held = Throwaway {
        page: Some(page),
        openers: engine.openers.clone(),
    };
    let page = held.page.as_mut().ok_or_else(gone)?;
    let open = OpenParams {
        url: params.url.clone(),
        width: None,
        height: None,
        local_storage: Default::default(),
        timeout_ms: u32::try_from(params.timeout().as_millis()).ok(),
    };
    let started = Instant::now();
    let opened = page.open(&open, size).await?;
    let elapsed_ms = u32::try_from(started.elapsed().as_millis()).unwrap_or(u32::MAX);
    let thumbnail = match params.thumbnail {
        true => Some(thumbnail(page, params.timeout()).await?),
        false => None,
    };
    held.close().await;
    Ok(Checked {
        url: opened.url,
        status: opened.status,
        elapsed_ms,
        title: opened.title,
        problems: opened.problems,
        thumbnail,
    })
}

fn gone() -> BrowserFailure {
    BrowserFailure::Failed("the check's page is gone".into())
}

/// The page's window, scaled so its longer side is [`THUMBNAIL_MAX_SIDE`] pixels at most.
async fn thumbnail(page: &Page, budget: Duration) -> Result<Thumbnail, BrowserFailure> {
    let (width, height) = (f64::from(page.size.width), f64::from(page.size.height));
    let clip = Region {
        x: 0.0,
        y: 0.0,
        width,
        height,
    };
    let scale = (f64::from(THUMBNAIL_MAX_SIDE) / width.max(height)).min(1.0);
    let shot = encode_within(
        clip,
        scale,
        false,
        Wanted::Any,
        budget,
        |params, timeout| {
            page.client.call(
                Some(page.session()),
                "Page.captureScreenshot",
                params,
                timeout,
            )
        },
    )
    .await?;
    let facts = check_image(&shot.bytes, &ImageLimits::default())
        .map_err(|e| BrowserFailure::Failed(format!("the thumbnail is unusable: {e}")))?;
    if facts.width > THUMBNAIL_MAX_SIDE || facts.height > THUMBNAIL_MAX_SIDE {
        return Err(BrowserFailure::Failed(format!(
            "the thumbnail came {}x{}, over {THUMBNAIL_MAX_SIDE} px a side",
            facts.width, facts.height
        )));
    }
    Ok(Thumbnail {
        mime_type: shot.mime.as_str().into(),
        width: facts.width,
        height: facts.height,
        data: shot.data,
    })
}

/// The check's page, closed when dropped: a check dropped at its deadline or failed half way
/// leaves no window in the engine.
struct Throwaway {
    page: Option<Page>,
    openers: Openers,
}

impl Throwaway {
    /// Closes the page now, waiting for the browser.
    async fn close(&mut self) {
        if let Some(page) = self.page.take() {
            self.openers.remove(page.target());
            page.close().await;
        }
    }
}

impl Drop for Throwaway {
    fn drop(&mut self) {
        let Some(page) = self.page.take() else {
            return;
        };
        self.openers.remove(page.target());
        // Dropped without a runtime (a test's end): the engine goes with it.
        if let Ok(runtime) = tokio::runtime::Handle::try_current() {
            runtime.spawn(page.close());
        }
    }
}
