//! WebRTC taken out of an agent's page, where the engine-wide policy does not reach.
//!
//! WebRTC's peer-to-peer traffic goes around the page's request guard ([`crate::guard`]): it is
//! not a request `Fetch` pauses. The launch policy that keeps it to proxied UDP
//! ([`crate::launch::args`]) is not relied on: Edge 159 does not apply it in a window whose
//! first document is a site's (measured 2026-12-29, see there). So each document of an agent's
//! page loses the API before its own scripts run:
//! a script added with `Page.addScriptToEvaluateOnNewDocument` on the page's session, which
//! reaches every frame of its process (`about:blank`, `srcdoc`, `data:` and `blob:` frames,
//! read in the tick they are made included), and on each frame the guard attaches, paused,
//! before it runs (a frame of another site, a sandboxed frame loaded from an address; its `Page`
//! domain on: without it the script never ran there).
//!
//! **Not reached in time:** a sandboxed `srcdoc` frame runs in a process of its own, and the
//! browser attaches it already committed, not paused (`waitingForDebugger: false`: a `srcdoc`
//! loads nothing, so nothing holds it), so its first scripts run before this script and keep
//! `RTCPeerConnection`. There only the engine-wide switch ([`crate::launch::args`]) closes it:
//! no candidate and no connection on Chrome 159 and Edge 159 (2026-12-29, `tests/webrtc.rs`).
//! The same frame's first requests also go before its guard turns `Fetch` on ([`crate::guard`]).
//!
//! The script deletes `RTCPeerConnection` and its old `webkitRTCPeerConnection` name, which
//! a page cannot rebuild: another realm of the same page has lost them too. A window the page
//! opens is a target of its own the script never runs in, and its first document is the
//! page's origin; such a window is closed anyway ([`crate::popups`]), so `window.open` and
//! `document.open` still open it (closed and logged as before) but with `noopener`: the page
//! gets no reference, and the window no `opener` to hand itself back through. A `javascript:`
//! address, which would run in that window, or in a window of that name a link opened, with
//! `opener` set, opens `about:blank` instead ([`SCRIPT`]). Workers have no `RTCPeerConnection`.
//!
//! **Known gap, open:** a window the page opens with an address (`window.open(url)`, a link, a
//! form, a named target) loads its own document in a target of its own, without this script
//! and without the guard, until [`crate::popups`] closes it: its first request reached the
//! site before the close on Chrome 159 and Edge 159 (2026-12-29). A link or a form with a
//! named target also opens it with `opener` set: with a `javascript:` address, the address runs
//! in it and hands the window, `RTCPeerConnection` included, back to the page
//! (`opener.got(window)`, Chrome 159 and Edge 159). This script cannot close that soundly: a
//! link's or form's address and target can change after any check of a click or a submit, and
//! `form.submit()` fires no event. In such a window WebRTC is held by the launch policy on
//! Chrome only: Edge 159 does not apply it in a window a page opens, whatever its first
//! document (a `javascript:` link's or form's window, measured from the person's page, where
//! nothing closes it: no candidate on Chrome; 4 and two peers connected on Edge). Holding such
//! a window paused until it is closed (`Target.setAutoAttach` on the browser, paused) hung its
//! opener's input on Chrome 159. `tests/webrtc.rs` checks every other case on Chrome and Edge.
//!
//! When the page becomes the person's ([`crate::page::Page::lift_limits`]) the scripts are
//! removed, and the adoption waits for the removals ([`LIFT_WAIT`] at most): a document it
//! loads next has WebRTC again. One already loaded keeps it out until it is reloaded.

use crate::client::{CALL_TIMEOUT, CdpClient, CdpError};
use crate::page::lock;
use serde_json::{Value, json};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::task::JoinHandle;

/// How long an adoption waits for the scripts' removals: past it the tab is handed over
/// anyway, its removals still on their way.
pub(crate) const LIFT_WAIT: Duration = Duration::from_secs(5);

/// What runs first in each document of an agent's page. Everything it uses later is taken
/// now, before the page's own scripts can replace it: the page's `Reflect`, `String`,
/// prototypes, `this` and the arguments' own conversions are never trusted at call time.
///
/// Each way a page gets back a window it opens is closed: `window.open` (on the window itself;
/// the window's prototypes have none), `document.open` with three arguments, which is
/// `window.open` of the document's window, and `documentPictureInPicture.requestWindow`, whose
/// window starts empty and has the API, refused. A window still opens through the first two,
/// closed and logged by [`crate::popups`] as before, with `noopener` in place of the page's
/// features; the page gets `null`, and an exception it could see (a conversion of its own
/// arguments) is swallowed with the rest. The address is resolved with the URL parser taken
/// now (which drops tabs, newlines and leading spaces, as `window.open` does) and opened as
/// it serialized: a `javascript:` one opens `about:blank`, so it runs in no window.
pub(crate) const SCRIPT: &str = r"(() => {
  'use strict';
  const win = window;
  const apply = Reflect.apply;
  const text = String;
  const Refused = DOMException;
  const documents = Document.prototype;
  const open = win.open;
  const openDocument = documents.open;
  const pip = win.DocumentPictureInPicture;
  const Url = URL;
  const getter = (proto, name) => Reflect.getOwnPropertyDescriptor(proto, name).get;
  const hrefOf = getter(Url.prototype, 'href');
  const schemeOf = getter(Url.prototype, 'protocol');
  const baseOf = getter(Node.prototype, 'baseURI');
  const doc = win.document;
  delete win.RTCPeerConnection;
  delete win.webkitRTCPeerConnection;
  const arg = (args, i, otherwise) =>
    (args.length > i && args[i] !== undefined ? text(args[i]) : otherwise);
  const address = (url) => {
    if (url === '') return '';
    const parsed = new Url(url, apply(baseOf, doc, []));
    return apply(schemeOf, parsed, []) === 'javascript:' ? 'about:blank' : apply(hrefOf, parsed, []);
  };
  const opened = (args) => {
    try {
      apply(open, win, [address(arg(args, 0, '')), arg(args, 1, '_blank'), 'noopener']);
    } catch (_) {}
    return null;
  };
  win.open = function open() { return opened(arguments); };
  documents.open = function open() {
    return arguments.length > 2 ? opened(arguments) : apply(openDocument, this, arguments);
  };
  if (pip) {
    pip.prototype.requestWindow = async function requestWindow() {
      throw new Refused('No picture-in-picture window in an agent\'s page.', 'NotAllowedError');
    };
  }
})();";

/// The scripts of one page, by session, until it is lifted.
#[derive(Debug, Default)]
struct State {
    lifted: bool,
    /// `(session, identifier)` of each script added and not yet removed.
    scripts: Vec<(String, String)>,
}

/// WebRTC kept out of one agent's page: shared by its guards, lifted by the page.
#[derive(Debug, Clone, Default)]
pub(crate) struct WebRtcOff(Arc<Mutex<State>>);

impl WebRtcOff {
    /// Adds [`SCRIPT`] to the documents `session` loads from now on; nothing once the page is
    /// lifted. Before anything loads in the session: an error leaves the session unguarded,
    /// so its caller must not let it run.
    pub(crate) async fn close_in(&self, client: &CdpClient, session: &str) -> Result<(), CdpError> {
        if lock(&self.0).lifted {
            return Ok(());
        }
        let added = client
            .call(
                Some(session),
                "Page.addScriptToEvaluateOnNewDocument",
                // Also in the document already there: a frame of another site is attached with
                // its first document made, paused before its scripts run.
                json!({ "source": SCRIPT, "runImmediately": true }),
                CALL_TIMEOUT,
            )
            .await?;
        let Some(identifier) = added.get("identifier").and_then(Value::as_str) else {
            return Err(CdpError::Protocol {
                method: "Page.addScriptToEvaluateOnNewDocument".into(),
                message: "no identifier in the answer".into(),
            });
        };
        let mut state = lock(&self.0);
        if state.lifted {
            // Lifted while it was added: removed at once, as the others were.
            drop(state);
            remove(client.clone(), session.to_owned(), identifier.to_owned());
        } else {
            state
                .scripts
                .push((session.to_owned(), identifier.to_owned()));
        }
        Ok(())
    }

    /// The session `session` has ended: its script went with it.
    pub(crate) fn forget(&self, session: &str) {
        lock(&self.0).scripts.retain(|(s, _)| s != session);
    }

    /// The page is the person's now: every script is removed, and no session gets one again.
    /// The removals are sent at once; the future answered ends once the browser answered them
    /// all, or after [`LIFT_WAIT`], whichever comes first. It never fails: a removal refused
    /// or unanswered leaves that script in place, and the page is the person's all the same.
    pub(crate) fn lift(&self, client: &CdpClient) -> impl Future<Output = ()> + Send + 'static {
        let scripts = {
            let mut state = lock(&self.0);
            state.lifted = true;
            std::mem::take(&mut state.scripts)
        };
        let removals: Vec<JoinHandle<()>> = scripts
            .into_iter()
            .map(|(session, identifier)| remove(client.clone(), session, identifier))
            .collect();
        async move {
            let all = async {
                for removal in removals {
                    let _ = removal.await;
                }
            };
            let _ = tokio::time::timeout(LIFT_WAIT, all).await;
        }
    }
}

/// Removes the script `identifier` of `session` in a task of its own, which ends once the
/// browser answered; a session gone meanwhile has nothing left to remove.
fn remove(client: CdpClient, session: String, identifier: String) -> JoinHandle<()> {
    tokio::spawn(async move {
        let _ = client
            .call(
                Some(&session),
                "Page.removeScriptToEvaluateOnNewDocument",
                json!({ "identifier": identifier }),
                CALL_TIMEOUT,
            )
            .await;
    })
}

#[cfg(test)]
#[path = "webrtc_tests.rs"]
mod tests;
