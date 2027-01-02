//! A cast's command task: what the browser is told for one owner's cast (start, stop,
//! acknowledge, the colour scheme its page prefers), one command after another, so a stop never
//! overtakes its start and a scheme comes before the frames it paints.
//!
//! The scheme ([`ColorScheme`], the theme Papote shows) is kept by the task and told to each page
//! the owner attaches, a replaced page's included, as `prefers-color-scheme`
//! (`Emulation.setEmulatedMedia`). Measured 2027-01-02 on Edge, Windows in dark mode: a page that
//! has not drawn yet (a new tab, a navigation not committed) is painted rgb(18, 18, 18) without
//! it and white with `light`; `Emulation.setDefaultBackgroundColorOverride` changes nothing.

use crate::client::{CALL_TIMEOUT, CdpClient};
use papote_core::plugin::browser::screencast::{CastAction, ColorScheme};
use serde_json::{Value, json};
use tokio::sync::mpsc;

/// What a cast's task sends the browser, in order.
#[derive(Debug)]
pub(super) enum Command {
    /// The owner's page is now this session's.
    Attach(CdpClient, String),
    /// That session's page is gone.
    Detach(String),
    /// Start, stop or acknowledge, on the current page.
    Act(CastAction),
    /// The owner's pages prefer this scheme, the current one and those attached later.
    Prefer(ColorScheme),
}

/// The command that sets the scheme a page prefers.
const SET_MEDIA: &str = "Emulation.setEmulatedMedia";

fn media_of(scheme: ColorScheme) -> Value {
    json!({ "features": [{ "name": "prefers-color-scheme", "value": scheme.as_str() }] })
}

/// Sends a cast's commands to the browser, one after another, until the cast is dropped. A
/// command the browser refuses (its page just closed) is dropped: the page's end detaches it.
pub(super) async fn run(mut queue: mpsc::UnboundedReceiver<Command>) {
    let mut page: Option<(CdpClient, String)> = None;
    let mut scheme: Option<ColorScheme> = None;
    while let Some(command) = queue.recv().await {
        let (method, params) = match command {
            Command::Attach(client, session) => {
                page = Some((client, session));
                match scheme {
                    Some(s) => (SET_MEDIA, media_of(s)),
                    None => continue,
                }
            }
            Command::Detach(session) => {
                if page.as_ref().is_some_and(|(_, s)| *s == session) {
                    page = None;
                }
                continue;
            }
            Command::Prefer(s) if scheme == Some(s) => continue,
            Command::Prefer(s) => {
                scheme = Some(s);
                (SET_MEDIA, media_of(s))
            }
            Command::Act(CastAction::Start(s)) => (
                "Page.startScreencast",
                json!({
                    "format": "jpeg",
                    "quality": s.quality,
                    "maxWidth": s.max_width,
                    "maxHeight": s.max_height,
                    "everyNthFrame": 1,
                }),
            ),
            Command::Act(CastAction::Stop) => ("Page.stopScreencast", json!({})),
            Command::Act(CastAction::AckBrowser(id)) => {
                ("Page.screencastFrameAck", json!({ "sessionId": id }))
            }
            Command::Act(_) => continue,
        };
        if let Some((client, session)) = page.as_ref() {
            let _ = client
                .call(Some(session), method, params, CALL_TIMEOUT)
                .await;
        }
    }
}
