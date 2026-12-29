//! `click`, `type` and `press` on a page (piece 3). The input is real: mouse and key events go
//! through CDP's `Input.dispatchMouseEvent` and `Input.dispatchKeyEvent`, and typed text through
//! `Input.insertText` (so any character types, not only a US keyboard's), so
//! the page sees trusted events, never synthetic DOM ones.

use crate::input_scripts as js;
use crate::keys::{Strokes, browser_chord, strokes};
use crate::locate::added;
use crate::page::Page;
use crate::typing::{PERSON_TYPING, person_is_typing};
use papote_core::plugin::browser::{
    BrowserFailure, ClickParams, Clicked, PressParams, Pressed, TypeParams, Typed,
};
use serde_json::{Value, json};
use std::time::Duration;
use tokio::time::Instant;

/// What [`Page::focused`] says when no field has the focus: the keys go to the page itself.
const BODY_FOCUS: &str = "the page (body)";
/// How long a click waits for a navigation to start before answering it did not navigate.
const NAVIGATION_START: Duration = Duration::from_millis(500);
/// How long a click waits for the document it navigated to, to finish loading.
const NAVIGATION_LOAD: Duration = Duration::from_secs(10);

impl Page {
    /// `browser.click`.
    pub(crate) async fn click(&self, params: &ClickParams) -> Result<Clicked, BrowserFailure> {
        self.to_front().await?;
        let answer = self.click_element(params).await;
        self.release_input().await;
        answer
    }

    /// `browser.type`.
    pub(crate) async fn type_text(&self, params: &TypeParams) -> Result<Typed, BrowserFailure> {
        self.to_front().await?;
        let answer = self.type_into(params).await;
        self.release_input().await;
        answer
    }

    /// `browser.press`.
    pub(crate) async fn press(&self, params: &PressParams) -> Result<Pressed, BrowserFailure> {
        self.to_front().await?;
        let answer = self.press_key(params).await;
        self.release_input().await;
        answer
    }

    /// The person wins: fails when they typed a moment ago in the field `element` is or holds,
    /// where this call's click, text or key would land.
    async fn yield_to_person(
        &self,
        element: &crate::locate::Element,
    ) -> Result<(), BrowserFailure> {
        if !self.typing.within(PERSON_TYPING) {
            return Ok(());
        }
        let busy = self
            .call_on(&element.object_id, js::HOLDS_FOCUS, &[])
            .await?;
        match busy == Value::Bool(true) {
            true => Err(person_is_typing(&element.description)),
            false => Ok(()),
        }
    }

    async fn click_element(&self, params: &ClickParams) -> Result<Clicked, BrowserFailure> {
        let locator = params.locator().ok_or_else(|| invalid("click"))?;
        let element = self.element(&locator).await?;
        self.yield_to_person(&element).await?;
        let at = self.actionable_point(&element).await?;
        let before = self.problems();
        let mut navigations = self.navigations.clone();
        let started = navigations.borrow().count;
        let mouse = |kind: &str| {
            json!({
                "type": kind, "x": at.x, "y": at.y, "button": params.button, "clickCount": 1,
            })
        };
        self.input(
            "Input.dispatchMouseEvent",
            json!({ "type": "mouseMoved", "x": at.x, "y": at.y }),
        )
        .await?;
        self.input("Input.dispatchMouseEvent", mouse("mousePressed"))
            .await?;
        self.input("Input.dispatchMouseEvent", mouse("mouseReleased"))
            .await?;
        let navigated = matches!(
            tokio::time::timeout(
                NAVIGATION_START,
                navigations.wait_for(|n| n.count > started)
            )
            .await,
            Ok(Ok(_))
        );
        if navigated {
            // A document still loading after this is reported where it got to.
            let _ =
                tokio::time::timeout(NAVIGATION_LOAD, navigations.wait_for(|n| !n.loading)).await;
        }
        let place = match self.place().await {
            Ok(place) => Some(place),
            // Between two documents: the new one answers in a moment.
            Err(_) => {
                tokio::time::sleep(Duration::from_millis(200)).await;
                self.place().await.ok()
            }
        };
        let (url, title) = place.map(|p| (p.url, p.title)).unwrap_or_default();
        Ok(Clicked {
            clicked: element.description,
            at,
            navigated,
            url,
            title,
            problems: added(before, self.problems()),
        })
    }

    async fn type_into(&self, params: &TypeParams) -> Result<Typed, BrowserFailure> {
        let locator = params.locator().ok_or_else(|| invalid("type"))?;
        let element = self.element(&locator).await?;
        if !element.field {
            return Err(BrowserFailure::Failed(format!(
                "{} is not a field type can type into: name an input, a textarea or a \
                 contenteditable element that is neither disabled nor read-only",
                element.description
            )));
        }
        self.yield_to_person(&element).await?;
        self.actionable_point(&element).await?;
        let before = self.problems();
        let focused = self.call_on(&element.object_id, js::FOCUS, &[]).await?;
        if focused != Value::Bool(true) {
            return Err(BrowserFailure::Failed(format!(
                "{} did not take the focus",
                element.description
            )));
        }
        let clear = params.clear();
        if clear {
            let held = self
                .call_on(&element.object_id, js::SELECT_ALL, &[])
                .await?;
            if held == Value::Bool(true) {
                self.tap("Backspace").await?;
            }
        } else {
            self.call_on(&element.object_id, js::CARET_TO_END, &[])
                .await?;
        }
        if !params.text.is_empty() {
            self.input("Input.insertText", json!({ "text": params.text }))
                .await?;
        }
        if params.submit {
            self.tap("Enter").await?;
        }
        Ok(Typed {
            typed: element.description,
            length: u32::try_from(params.text.chars().count()).unwrap_or(u32::MAX),
            cleared: clear,
            submitted: params.submit,
            problems: added(before, self.problems()),
        })
    }

    /// Presses `name` and lets it go at once.
    async fn tap(&self, name: &str) -> Result<(), BrowserFailure> {
        let keys =
            strokes(name, &[]).ok_or_else(|| BrowserFailure::Failed(format!("no key {name}")))?;
        self.send_keys(&keys, Duration::ZERO).await.map(|_| ())
    }

    async fn press_key(&self, params: &PressParams) -> Result<Pressed, BrowserFailure> {
        let keys = strokes(&params.key, &params.modifiers).ok_or_else(|| {
            BrowserFailure::Invalid(format!(
                "browser.press: {:?} is not a key of a US keyboard: give a character, a name \
                 (Enter, Space, ArrowLeft, Escape, F5…) or a code (KeyA, Digit1)",
                params.key
            ))
        })?;
        if let Some(chord) = browser_chord(&params.key, &params.modifiers) {
            return Err(BrowserFailure::Invalid(format!(
                "browser.press: {chord} is a browser shortcut; press refuses it so the page stays open"
            )));
        }
        if let Some(locator) = params.locator() {
            let element = self.element(&locator).await?;
            self.yield_to_person(&element).await?;
            let focused = self.call_on(&element.object_id, js::FOCUS, &[]).await?;
            if focused != Value::Bool(true) {
                return Err(BrowserFailure::Failed(format!(
                    "{} cannot take the focus, and keys go to the focused element: name a \
                     focusable element, or give selector \"body\" to press on the page",
                    element.description
                )));
            }
        }
        let to = self.focused().await;
        // No element named: the keys go to the focused field, which the person may be typing in.
        if params.locator().is_none() && self.typing.within(PERSON_TYPING) && to != BODY_FOCUS {
            return Err(person_is_typing(&to));
        }
        let before = self.problems();
        let hold = Duration::from_millis(u64::from(params.hold_ms()));
        let held = self.send_keys(&keys, hold).await?;
        let url = self.place().await.map(|p| p.url).unwrap_or_default();
        Ok(Pressed {
            key: keys.key,
            code: keys.code,
            to,
            held_ms: u32::try_from(held.as_millis()).unwrap_or(u32::MAX),
            url,
            problems: added(before, self.problems()),
        })
    }

    /// Sends the input event `method` with `params`, marked as the owner's own input while it
    /// is dispatched: a `confirm` its handler opens is accepted ([`crate::dialog`]). The mark
    /// lasts from the send to the engine's answer, which is longer than the handlers: a
    /// `confirm` a timer of the page opens in between, before the page got the event, cannot
    /// be told from the handler's and is accepted too; and an event that reaches the engine
    /// while such a dialog shows is dropped by it and answered as sent all the same.
    async fn input(&self, method: &str, params: Value) -> Result<Value, BrowserFailure> {
        let _acting = self.acting.now();
        self.call(method, params).await
    }

    /// Sends `keys` ([`send_strokes`]).
    async fn send_keys(&self, keys: &Strokes, hold: Duration) -> Result<Duration, BrowserFailure> {
        send_strokes(keys, hold, |event| {
            self.input("Input.dispatchKeyEvent", event.clone())
        })
        .await
    }
}

/// Sends `keys` through `send`: the modifiers down, the key down, `hold`, the key up, the
/// modifiers up. Answers how long the key was down, from its keydown sent to its keyup sent.
/// After a failure the key and the modifiers are still sent up, so none stays held down in the
/// page's input state for the next call; the first failure is the answer.
pub(crate) async fn send_strokes<'a, F, Fut>(
    keys: &'a Strokes,
    hold: Duration,
    send: F,
) -> Result<Duration, BrowserFailure>
where
    F: Fn(&'a Value) -> Fut,
    Fut: std::future::Future<Output = Result<Value, BrowserFailure>>,
{
    let pressed = async {
        for event in &keys.before {
            send(event).await?;
        }
        send(&keys.down).await?;
        let down = Instant::now();
        tokio::time::sleep(hold).await;
        let held = down.elapsed();
        send(&keys.up).await?;
        Ok(held)
    }
    .await;
    if pressed.is_err() {
        let _ = send(&keys.up).await;
    }
    let mut released = Ok(());
    for event in &keys.after {
        if let Err(e) = send(event).await {
            released = released.and(Err(e));
        }
    }
    let held = pressed?;
    released.map(|()| held)
}

/// A request that reached the engine without what its parse guarantees.
fn invalid(method: &str) -> BrowserFailure {
    BrowserFailure::Invalid(format!("browser.{method}: name the element"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;

    #[tokio::test]
    async fn a_failed_key_still_lets_its_modifiers_go() {
        let keys = Strokes {
            before: vec![json!("ctrl down")],
            down: json!("key down"),
            up: json!("key up"),
            after: vec![json!("ctrl up")],
            key: "a".into(),
            code: "KeyA".into(),
        };
        let sent = Mutex::new(Vec::new());
        let answer = send_strokes(&keys, Duration::ZERO, |event: &Value| {
            sent.lock().expect("the list").push(event.clone());
            let failed = *event == json!("key down");
            async move {
                match failed {
                    true => Err(BrowserFailure::Failed("the browser has stopped".into())),
                    false => Ok(Value::Null),
                }
            }
        })
        .await;
        assert!(matches!(answer, Err(BrowserFailure::Failed(m)) if m.contains("stopped")));
        assert_eq!(
            *sent.lock().expect("the list"),
            [
                json!("ctrl down"),
                json!("key down"),
                json!("key up"),
                json!("ctrl up")
            ]
        );
    }
}
