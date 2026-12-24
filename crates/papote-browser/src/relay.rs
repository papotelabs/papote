//! The person's input relayed to an owner's page (wiki: Browser plugin, piece 10): the events
//! the shell sends over a stream, as CDP's `Input.dispatchMouseEvent`, `dispatchKeyEvent` and
//! `insertText`, so the page sees trusted events as from a real mouse and keyboard.
//!
//! One [`Relay`] per owner, beside its cast: it follows the owner's page as the cast does
//! (attached, detached). Its events wait in the core's [`RelayQueue`] (moves and wheel turns
//! coalesced, the rest bounded) and one task sends them in order, the next once the browser
//! answered the last: the browser paces the person's input, and a flood of moves never queues.

use crate::client::{CALL_TIMEOUT, CdpClient};
use crate::keys::{browser_chord, key_code, modifier_bits};
use crate::page::lock;
use crate::typing::PersonTyping;
use papote_core::plugin::browser::screencast::relay::{
    KeyKind, MouseKind, ScreencastKeyParams, ScreencastMouseParams,
};
use papote_core::plugin::browser::screencast::{RelayInput, RelayQueue};
use papote_core::plugin::browser::{BrowserFailure, Modifier};
use serde_json::{Value, json};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::sync::Notify;
use tokio::task::JoinHandle;

/// How long the browser has to take one wheel turn: it answers once the page handled it.
const WHEEL_ANSWER: Duration = Duration::from_secs(5);

/// The page input goes to, and whether it was brought to the front since attached.
#[derive(Debug)]
struct Target {
    client: CdpClient,
    session: String,
    fronted: bool,
}

#[derive(Debug, Default)]
struct State {
    queue: RelayQueue,
    target: Option<Target>,
}

#[derive(Debug, Default)]
struct Shared {
    state: Mutex<State>,
    wake: Notify,
}

/// One owner's input relay: its queue and the task that sends it. Dropping it stops the task.
#[derive(Debug)]
pub(crate) struct Relay {
    shared: Arc<Shared>,
    worker: JoinHandle<()>,
    /// When the person last typed through it.
    typing: PersonTyping,
}

impl Drop for Relay {
    fn drop(&mut self) {
        self.worker.abort();
    }
}

impl Relay {
    /// A relay with no page yet; its task waits for events.
    pub(crate) fn new() -> Self {
        let shared = Arc::new(Shared::default());
        let worker = tokio::spawn(send_all(shared.clone()));
        Self {
            shared,
            worker,
            typing: PersonTyping::default(),
        }
    }

    /// When the person last typed through this relay.
    pub(crate) fn typing(&self) -> PersonTyping {
        self.typing.clone()
    }

    /// The owner's page is now `session` of `client`: input goes there.
    pub(crate) fn attached(&self, client: &CdpClient, session: &str) {
        let mut state = lock(&self.shared.state);
        state.queue.clear();
        state.target = Some(Target {
            client: client.clone(),
            session: session.to_owned(),
            fronted: false,
        });
    }

    /// The page of `session` is gone: what waited for it is dropped.
    pub(crate) fn detached(&self, session: &str) {
        let mut state = lock(&self.shared.state);
        if state.target.as_ref().is_some_and(|t| t.session == session) {
            state.target = None;
            state.queue.clear();
        }
    }

    /// Queues `input` for the owner's page. Refused when the owner has no page open, when it is
    /// one of the browser's own shortcuts (decision 15), or when the page is not taking input.
    pub(crate) fn push(&self, input: RelayInput) -> Result<(), BrowserFailure> {
        if let RelayInput::Key(key) = &input {
            refuse_chord(key)?;
        }
        {
            let mut state = lock(&self.shared.state);
            if state.target.is_none() {
                return Err(BrowserFailure::Failed(
                    "the page is closed: input waits for it to open".into(),
                ));
            }
            if types(&input) {
                self.typing.mark();
            }
            state.queue.push(input)?;
        }
        self.shared.wake.notify_one();
        Ok(())
    }
}

/// Whether `input` is the person typing: a key going down, a char or inserted text (not a key
/// going up, nor the mouse).
fn types(input: &RelayInput) -> bool {
    match input {
        RelayInput::Key(key) => key.kind != KeyKind::Up,
        RelayInput::Text(_) => true,
        RelayInput::Mouse(_) => false,
    }
}

/// Refuses a key going down (or a char) that is a browser shortcut, by its `key` or its `code`:
/// the person's own keys are theirs, but these act on the headless browser's window, not on the
/// page (Ctrl+W closes it, Ctrl+Shift+K duplicates it, Ctrl+T opens a tab no one sees). The
/// Browser tab gives Back, Forward and Reload as its own buttons.
fn refuse_chord(key: &ScreencastKeyParams) -> Result<(), BrowserFailure> {
    if key.kind == KeyKind::Up {
        return Ok(());
    }
    let chord = browser_chord(&key.key, &key.modifiers).or_else(|| {
        (!key.code.is_empty())
            .then(|| browser_chord(&key.code, &key.modifiers))
            .flatten()
    });
    match chord {
        Some(chord) => Err(BrowserFailure::Invalid(format!(
            "{chord} is a browser shortcut; the page does not take it, so the page stays open"
        ))),
        None => Ok(()),
    }
}

/// Sends the queue's events one after another, each once the last was answered, for as long as
/// the relay lives. A failed event (its page closing) is dropped: the page's end detaches it.
async fn send_all(shared: Arc<Shared>) {
    loop {
        let next = {
            let mut guard = lock(&shared.state);
            let State { queue, target } = &mut *guard;
            target.as_mut().and_then(|target| state_next(target, queue))
        };
        let Some((client, session, front, input)) = next else {
            shared.wake.notified().await;
            continue;
        };
        if front {
            // A page behind another renders nothing, so takes no wheel; its own window is never
            // behind, but the engine's focus may be elsewhere.
            let _ = client
                .call(Some(&session), "Page.bringToFront", json!({}), CALL_TIMEOUT)
                .await;
        }
        let (method, params, wait) = cdp_of(input);
        let _ = client.call(Some(&session), method, params, wait).await;
    }
}

/// The next event and where it goes; `true` when the page is to be brought to the front first.
fn state_next(
    target: &mut Target,
    queue: &mut RelayQueue,
) -> Option<(CdpClient, String, bool, RelayInput)> {
    let input = queue.pop()?;
    let front = !std::mem::replace(&mut target.fronted, true);
    Some((target.client.clone(), target.session.clone(), front, input))
}

/// The CDP command that sends `input`, and how long the browser has to answer it.
fn cdp_of(input: RelayInput) -> (&'static str, Value, Duration) {
    match input {
        RelayInput::Mouse(mouse) => {
            let wait = if mouse.kind == MouseKind::Wheel {
                WHEEL_ANSWER
            } else {
                CALL_TIMEOUT
            };
            ("Input.dispatchMouseEvent", mouse_event(&mouse), wait)
        }
        RelayInput::Key(key) => ("Input.dispatchKeyEvent", key_event(&key), CALL_TIMEOUT),
        RelayInput::Text(text) => ("Input.insertText", json!({ "text": text }), CALL_TIMEOUT),
    }
}

/// One `Input.dispatchMouseEvent`. A press or release counts one click unless told otherwise.
pub(crate) fn mouse_event(m: &ScreencastMouseParams) -> Value {
    let kind = match m.kind {
        MouseKind::Move => "mouseMoved",
        MouseKind::Down => "mousePressed",
        MouseKind::Up => "mouseReleased",
        MouseKind::Wheel => "mouseWheel",
    };
    let clicks = match m.kind {
        MouseKind::Down | MouseKind::Up => m.click_count.unwrap_or(1),
        MouseKind::Move | MouseKind::Wheel => 0,
    };
    let mut event = json!({
        "type": kind, "x": m.x, "y": m.y, "modifiers": modifier_bits(&m.modifiers),
        "button": m.button.map_or("none", |b| b.cdp()), "buttons": m.buttons,
        "clickCount": clicks, "pointerType": "mouse",
    });
    if m.kind == MouseKind::Wheel {
        event["deltaX"] = json!(m.delta_x.unwrap_or(0.0));
        event["deltaY"] = json!(m.delta_y.unwrap_or(0.0));
    }
    event
}

/// One `Input.dispatchKeyEvent`. A key going down that types text is a `keyDown` with it (the
/// page sees keydown, keypress and input); one that types nothing a `rawKeyDown`. Enter types
/// `"\r"` when the shell gave no text, as a keyboard's does, so a form's implicit submission
/// happens. The key code comes from the shell, else from `code`, else from `key`.
pub(crate) fn key_event(k: &ScreencastKeyParams) -> Value {
    let bits = modifier_bits(&k.modifiers);
    // Alt, Ctrl or Meta with Enter is a command, not a typed line break; Shift+Enter types one.
    let command = modifier_bits(&[Modifier::Alt, Modifier::Control, Modifier::Meta]);
    let text = match (&k.text, k.kind) {
        (Some(t), _) if !t.is_empty() => Some(t.as_str()),
        (None, KeyKind::Down) if k.key == "Enter" && bits & command == 0 => Some("\r"),
        _ => None,
    };
    let kind = match k.kind {
        KeyKind::Down if text.is_some() => "keyDown",
        KeyKind::Down => "rawKeyDown",
        KeyKind::Up => "keyUp",
        KeyKind::Char => "char",
    };
    let code = k
        .key_code
        .or_else(|| key_code(&k.code))
        .or_else(|| key_code(&k.key))
        .unwrap_or(0);
    let mut event = json!({
        "type": kind, "key": k.key, "code": k.code, "modifiers": bits,
        "windowsVirtualKeyCode": code, "nativeVirtualKeyCode": code,
        "location": k.location, "isKeypad": k.location == 3, "autoRepeat": k.repeat,
    });
    if let Some(text) = text {
        event["text"] = json!(text);
        event["unmodifiedText"] = json!(text);
    }
    event
}

#[cfg(test)]
#[path = "relay_tests.rs"]
mod tests;
