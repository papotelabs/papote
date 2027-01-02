//! What a call sends when it is dropped half way (the host drops a call whose share was
//! revoked, a plugin call times out), so it leaves nothing behind in the engine:
//!
//! - an input call: a key held for `holdMs`, its modifiers, a mouse button pressed and not yet
//!   released. The browser keeps them down in the page's input state otherwise, for the
//!   person's next keys and clicks. A call that ends on its own releases them itself
//!   ([`crate::input::send_strokes`]) and disarms this;
//! - a page being made: the window made for it, which would stay open, blank, with nobody
//!   holding it ([`crate::page::Page::create`]).

use crate::client::{CALL_TIMEOUT, CdpClient};
use crate::keys::Strokes;
use serde_json::{Value, json};

/// The key event method.
const KEY: &str = "Input.dispatchKeyEvent";
/// The mouse event method.
const MOUSE: &str = "Input.dispatchMouseEvent";

/// Events sent from a task of their own when this is dropped armed.
#[derive(Debug)]
pub(crate) struct Release {
    client: CdpClient,
    /// The page's session; `None` for the browser's own (a window's close).
    session: Option<String>,
    events: Vec<(&'static str, Value)>,
}

impl Release {
    /// Lets `keys` go (the key up, then the modifiers up) when dropped armed.
    pub(crate) fn keys(client: &CdpClient, session: &str, keys: &Strokes) -> Self {
        let mut events = vec![(KEY, keys.up.clone())];
        events.extend(keys.after.iter().map(|e| (KEY, e.clone())));
        Self::of(client, Some(session), events)
    }

    /// Lets the mouse button of `released` (a `mouseReleased` event) go when dropped armed.
    pub(crate) fn mouse(client: &CdpClient, session: &str, released: Value) -> Self {
        Self::of(client, Some(session), vec![(MOUSE, released)])
    }

    /// Closes the window `target` when dropped armed: a page dropped while it was being made.
    pub(crate) fn window(client: &CdpClient, target: &str) -> Self {
        let close = ("Target.closeTarget", json!({ "targetId": target }));
        Self::of(client, None, vec![close])
    }

    fn of(client: &CdpClient, session: Option<&str>, events: Vec<(&'static str, Value)>) -> Self {
        Self {
            client: client.clone(),
            session: session.map(str::to_owned),
            events,
        }
    }

    /// The call sent the releases itself: nothing to send.
    pub(crate) fn disarm(mut self) {
        self.events.clear();
    }
}

impl Drop for Release {
    fn drop(&mut self) {
        if self.events.is_empty() {
            return;
        }
        // Dropped outside a runtime (the engine is gone with it): nothing to send to.
        let Ok(runtime) = tokio::runtime::Handle::try_current() else {
            return;
        };
        let (client, session) = (self.client.clone(), self.session.take());
        let events = std::mem::take(&mut self.events);
        // An up for a key or button never sent down does nothing; a window gone is closed.
        runtime.spawn(async move {
            for (method, params) in events {
                let _ = client
                    .call(session.as_deref(), method, params, CALL_TIMEOUT)
                    .await;
            }
        });
    }
}
