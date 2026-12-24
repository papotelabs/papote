//! The person's input relayed to a streamed page (wiki: Browser plugin, decisions 7 and 15,
//! piece 10).
//!
//! The shell draws a page as frames ([`super`]); the person's pointer and keys over that picture
//! go back to the page as real input (CDP's `Input.dispatchMouseEvent`, `dispatchKeyEvent` and
//! `insertText`), through the stream that draws it. This module holds the pure parts: the
//! events as the shell sends them ([`ScreencastMouseParams`], [`ScreencastKeyParams`],
//! [`ScreencastTextParams`]) and their checks, who may send input to which page
//! ([`may_relay`]), and the queue that paces them ([`RelayQueue`]).
//!
//! **Coordinates are the page's**: `x` and `y` are CSS pixels of the page's viewport, as
//! `Input.dispatchMouseEvent` takes them. The shell maps a point of its picture there, with the
//! drawn frame's [`super::FrameMeta`]; the scroll offsets are not added (a viewport point is the
//! same whatever the page's scroll).
//!
//! **Paced by the page**: the engine sends one event at a time and the next once the browser
//! answered. Events wait in a [`RelayQueue`] meanwhile, where a run of mouse moves keeps only
//! the last and a run of wheel turns adds up, so a flood of moves never queues; other events
//! are bounded ([`MAX_QUEUED`]) and refused past it.

use super::super::input::check_modifiers;
use super::super::{BrowserFailure, Modifier, PageOwner};
use super::StreamId;
use serde::{Deserialize, Serialize};
use std::collections::VecDeque;
use ts_rs::TS;

/// The most events waiting for one page that are not moves or wheel turns (those coalesce).
/// A person does not type or click 64 events ahead of a page that answers in milliseconds; past
/// it the page is stuck, and more input is refused rather than kept.
pub const MAX_QUEUED: usize = 64;
/// The farthest a point may be, in CSS pixels, on either axis (a page is at most 3840 wide).
pub const MAX_COORDINATE: f64 = 100_000.0;
/// The largest wheel turn on either axis, in CSS pixels, after a run is added up.
pub const MAX_WHEEL_DELTA: f64 = 10_000.0;
/// How far apart, in CSS pixels on each axis, two wheel turns may be and still add up: a hand
/// on a touchpad drifts a little, but a turn farther off may be over another scroller.
pub const WHEEL_RUN_DISTANCE: f64 = 4.0;
/// The longest text one `screencast.text` inserts, in characters (as `browser.type`).
pub const MAX_RELAY_TEXT: usize = 100_000;
/// The longest `key` or `code` of a key event, in characters.
pub const MAX_KEY_NAME: usize = 64;
/// The longest text one key event types, in characters (a dead key's result, a grapheme).
pub const MAX_KEY_TEXT: usize = 16;

/// What a mouse event does.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename = "BrowserMouseKind")]
pub enum MouseKind {
    /// The pointer moved (`mouseMoved`). Coalesced: a run of moves sends the last.
    Move,
    /// A button went down (`mousePressed`).
    Down,
    /// A button went up (`mouseReleased`).
    Up,
    /// The wheel turned (`mouseWheel`), by `deltaX` and `deltaY`. A run at one point adds up.
    Wheel,
}

/// A mouse button, as CDP and `MouseEvent.button` name them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename = "BrowserRelayButton")]
pub enum RelayButton {
    /// The main button.
    Left,
    /// The wheel's button.
    Middle,
    /// The context-menu button.
    Right,
    /// The back button.
    Back,
    /// The forward button.
    Forward,
}

impl RelayButton {
    /// The name `Input.dispatchMouseEvent` takes.
    pub fn cdp(self) -> &'static str {
        match self {
            Self::Left => "left",
            Self::Middle => "middle",
            Self::Right => "right",
            Self::Back => "back",
            Self::Forward => "forward",
        }
    }
}

/// `screencast.mouse` params: one mouse event of the person on the stream's page.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[ts(export)]
pub struct ScreencastMouseParams {
    /// The stream whose page takes it: one this connection started, on the person's page.
    pub stream: StreamId,
    /// What happened.
    pub kind: MouseKind,
    /// Where, in CSS pixels of the page's viewport (not of the picture, not of the document).
    pub x: f64,
    /// Where, in CSS pixels of the page's viewport.
    pub y: f64,
    /// The button that went down or up (`MouseEvent.button`); for a move, the one held, if any.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub button: Option<RelayButton>,
    /// The buttons held, as `MouseEvent.buttons` (1 left, 2 right, 4 middle, 8 back,
    /// 16 forward); 0 when absent.
    #[serde(default)]
    #[ts(as = "Option<u8>", optional)]
    pub buttons: u8,
    /// For `down` and `up`: 1 for a click, 2 for the second of a double click
    /// (`MouseEvent.detail`); 1 when absent, at most 3.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub click_count: Option<u8>,
    /// The modifier keys held, each once.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[ts(as = "Option<Vec<Modifier>>", optional)]
    pub modifiers: Vec<Modifier>,
    /// For `wheel`: the horizontal turn, in CSS pixels (a line is 40, a page the viewport).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub delta_x: Option<f64>,
    /// For `wheel`: the vertical turn, in CSS pixels; positive scrolls down.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub delta_y: Option<f64>,
}

/// What a key event does.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename = "BrowserKeyKind")]
pub enum KeyKind {
    /// The key went down (`keydown`; with `text`, it also types it).
    Down,
    /// The key went up.
    Up,
    /// A character typed with no key of its own (CDP's `char`): `text` only types.
    Char,
}

/// `screencast.key` params: one key event of the person, as the shell's `KeyboardEvent` gave
/// it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[ts(export)]
pub struct ScreencastKeyParams {
    /// The stream whose page takes it.
    pub stream: StreamId,
    /// What happened.
    pub kind: KeyKind,
    /// `KeyboardEvent.key` (`a`, `A`, `Enter`, `Dead`).
    pub key: String,
    /// `KeyboardEvent.code`, the physical key (`KeyA`, `Enter`); may be empty.
    #[serde(default)]
    #[ts(as = "Option<String>", optional)]
    pub code: String,
    /// What the key types, for `down` and `char`: `key` for a printable key, `"\r"` for Enter;
    /// absent for a key that types nothing or a chord with Control, Alt or Meta.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub text: Option<String>,
    /// `KeyboardEvent.keyCode`, the Windows virtual key code, which Chromium acts on (Enter's
    /// submit, Backspace). Worked out from `code`, then `key`, when absent.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub key_code: Option<u32>,
    /// `KeyboardEvent.location`: 0 standard, 1 left, 2 right, 3 keypad.
    #[serde(default)]
    #[ts(as = "Option<u8>", optional)]
    pub location: u8,
    /// `KeyboardEvent.repeat`: the key is held and repeats.
    #[serde(default)]
    #[ts(as = "Option<bool>", optional)]
    pub repeat: bool,
    /// The modifier keys held, each once.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[ts(as = "Option<Vec<Modifier>>", optional)]
    pub modifiers: Vec<Modifier>,
}

/// `screencast.text` params: text inserted at the page's caret with no key events (CDP's
/// `Input.insertText`), as an input method commits it: what an IME composed, an emoji
/// picker's choice, a paste.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(deny_unknown_fields)]
#[ts(export)]
pub struct ScreencastTextParams {
    /// The stream whose page takes it.
    pub stream: StreamId,
    /// The text, 1 to [`MAX_RELAY_TEXT`] characters.
    pub text: String,
}

/// One event of the person for a page, checked.
#[derive(Debug, Clone, PartialEq)]
pub enum RelayInput {
    /// A mouse event.
    Mouse(ScreencastMouseParams),
    /// A key event.
    Key(ScreencastKeyParams),
    /// Inserted text.
    Text(String),
}

impl RelayInput {
    /// The stream's mouse event, checked: a point within [`MAX_COORDINATE`], a wheel turn that
    /// moves within [`MAX_WHEEL_DELTA`], at most three clicks, each modifier once.
    pub fn mouse(p: ScreencastMouseParams) -> Result<Self, BrowserFailure> {
        let finite = |name: &str, v: f64, max: f64| {
            if v.is_finite() && v.abs() <= max {
                Ok(())
            } else {
                Err(invalid(format!(
                    "{name} must be a number within ±{max}, not {v}"
                )))
            }
        };
        finite("x", p.x, MAX_COORDINATE)?;
        finite("y", p.y, MAX_COORDINATE)?;
        if p.x < 0.0 || p.y < 0.0 {
            return Err(invalid(format!(
                "the point ({}, {}) is outside the page: x and y are the page's CSS pixels, \
                 from its top-left corner",
                p.x, p.y
            )));
        }
        if p.buttons > 31 {
            return Err(invalid(format!(
                "buttons must be 0 to 31, not {}",
                p.buttons
            )));
        }
        if p.click_count.is_some_and(|c| c > 3) {
            return Err(invalid("clickCount must be 0 to 3".into()));
        }
        check_modifiers(&p.modifiers).map_err(invalid)?;
        let (dx, dy) = (p.delta_x.unwrap_or(0.0), p.delta_y.unwrap_or(0.0));
        finite("deltaX", dx, MAX_WHEEL_DELTA)?;
        finite("deltaY", dy, MAX_WHEEL_DELTA)?;
        if p.kind == MouseKind::Wheel && dx == 0.0 && dy == 0.0 {
            return Err(invalid("a wheel event needs deltaX or deltaY".into()));
        }
        if p.kind != MouseKind::Wheel && (p.delta_x.is_some() || p.delta_y.is_some()) {
            return Err(invalid("deltaX and deltaY belong to a wheel event".into()));
        }
        Ok(Self::Mouse(p))
    }

    /// The stream's key event, checked: a `key`, names of at most [`MAX_KEY_NAME`] characters,
    /// text of at most [`MAX_KEY_TEXT`] on a `down` or `char` only (`char` needs it).
    pub fn key(p: ScreencastKeyParams) -> Result<Self, BrowserFailure> {
        if p.key.is_empty() || p.key.chars().count() > MAX_KEY_NAME {
            return Err(invalid(format!(
                "key must be 1 to {MAX_KEY_NAME} characters, as KeyboardEvent.key"
            )));
        }
        if p.code.chars().count() > MAX_KEY_NAME {
            return Err(invalid(format!(
                "code must be at most {MAX_KEY_NAME} characters"
            )));
        }
        if p.location > 3 {
            return Err(invalid(format!(
                "location must be 0 to 3, not {}",
                p.location
            )));
        }
        check_modifiers(&p.modifiers).map_err(invalid)?;
        match (&p.text, p.kind) {
            (Some(t), _) if t.chars().count() > MAX_KEY_TEXT => {
                return Err(invalid(format!(
                    "a key types at most {MAX_KEY_TEXT} characters; send longer text with \
                     screencast.text"
                )));
            }
            (Some(_), KeyKind::Up) => {
                return Err(invalid("a key going up types nothing: no text".into()));
            }
            (None, KeyKind::Char) => return Err(invalid("a char event needs its text".into())),
            (Some(t), KeyKind::Char) if t.is_empty() => {
                return Err(invalid("a char event needs its text".into()));
            }
            _ => {}
        }
        Ok(Self::Key(p))
    }

    /// The stream's inserted text, checked: 1 to [`MAX_RELAY_TEXT`] characters.
    pub fn text(p: ScreencastTextParams) -> Result<Self, BrowserFailure> {
        let length = p.text.chars().count();
        if length == 0 || length > MAX_RELAY_TEXT {
            return Err(invalid(format!(
                "text must be 1 to {MAX_RELAY_TEXT} characters, not {length}"
            )));
        }
        Ok(Self::Text(p.text))
    }

    /// The mouse event, when it is a move or a wheel turn: what a later one may fold into.
    fn coalescable(&self) -> Option<&ScreencastMouseParams> {
        match self {
            Self::Mouse(m) if matches!(m.kind, MouseKind::Move | MouseKind::Wheel) => Some(m),
            _ => None,
        }
    }
}

fn invalid(why: String) -> BrowserFailure {
    BrowserFailure::Invalid(why)
}

/// Why the person's input may not reach a page: `-32002`.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("{0}")]
pub struct RelayRefusal(pub String);

/// Whether the person's input may reach `page`. The person's own page takes it. An agent's page
/// is read-only to the person (decision 7) until the person takes it over: `taken_over` says
/// whether the stream sending the input holds it now (`screencast.takeOver`,
/// [`super::Screencasts::holds_page`]).
pub fn may_relay(page: &PageOwner, taken_over: bool) -> Result<(), RelayRefusal> {
    match page {
        PageOwner::Person | PageOwner::Tab(_) => Ok(()),
        PageOwner::Conversation(_) if taken_over => Ok(()),
        PageOwner::Conversation(id) => Err(RelayRefusal(format!(
            "conversation {id}'s page is the agent's: it is watched read-only, and takes the \
             person's input only once the person takes it over"
        ))),
    }
}

/// The events waiting for one page, in order. A move pushed after a move at the same buttons
/// and modifiers folds into it, keeping the newer point; a wheel turn pushed after a wheel turn
/// at the same buttons, modifiers and point (within [`WHEEL_RUN_DISTANCE`]) adds up with it, and
/// a run whose turns cancel out is dropped. So a flood of moves keeps one, turns over two
/// scrollers stay apart, and the events that change the page's state (a button, a key, text)
/// all go, in order, up to [`MAX_QUEUED`] of them.
#[derive(Debug, Default)]
pub struct RelayQueue {
    waiting: VecDeque<RelayInput>,
}

impl RelayQueue {
    /// Adds `input` at the end, folding a move or wheel turn into the last event when it is of
    /// the same run. Refused when [`MAX_QUEUED`] events already wait: the page is not taking
    /// them.
    pub fn push(&mut self, input: RelayInput) -> Result<(), BrowserFailure> {
        if let (Some(last), Some(new)) = (
            self.waiting.back_mut().and_then(coalescable_mut),
            input.coalescable(),
        ) && same_run(last, new)
        {
            if new.kind == MouseKind::Wheel {
                let add = |a: Option<f64>, b: Option<f64>| {
                    let sum = a.unwrap_or(0.0) + b.unwrap_or(0.0);
                    Some(sum.clamp(-MAX_WHEEL_DELTA, MAX_WHEEL_DELTA))
                };
                last.delta_x = add(last.delta_x, new.delta_x);
                last.delta_y = add(last.delta_y, new.delta_y);
                if last.delta_x == Some(0.0) && last.delta_y == Some(0.0) {
                    // The turns cancel out: nothing to send, and the page refuses a turn of 0.
                    self.waiting.pop_back();
                    return Ok(());
                }
            }
            last.x = new.x;
            last.y = new.y;
            return Ok(());
        }
        if self.waiting.len() >= MAX_QUEUED {
            return Err(BrowserFailure::Failed(format!(
                "the page is not taking input: {MAX_QUEUED} events already wait for it"
            )));
        }
        self.waiting.push_back(input);
        Ok(())
    }

    /// The next event to send.
    pub fn pop(&mut self) -> Option<RelayInput> {
        self.waiting.pop_front()
    }

    /// Forgets every waiting event: the page closed.
    pub fn clear(&mut self) {
        self.waiting.clear();
    }

    /// How many events wait.
    pub fn len(&self) -> usize {
        self.waiting.len()
    }

    /// Whether none waits.
    pub fn is_empty(&self) -> bool {
        self.waiting.is_empty()
    }
}

fn coalescable_mut(input: &mut RelayInput) -> Option<&mut ScreencastMouseParams> {
    match input {
        RelayInput::Mouse(m) if matches!(m.kind, MouseKind::Move | MouseKind::Wheel) => Some(m),
        _ => None,
    }
}

/// Whether `new` folds into `last`: the same kind, buttons, button and modifiers, and for a
/// wheel turn the same point, give or take [`WHEEL_RUN_DISTANCE`] on each axis: turns over
/// another point may scroll another element.
fn same_run(last: &ScreencastMouseParams, new: &ScreencastMouseParams) -> bool {
    let near = |a: f64, b: f64| (a - b).abs() <= WHEEL_RUN_DISTANCE;
    let same_point = new.kind != MouseKind::Wheel || (near(last.x, new.x) && near(last.y, new.y));
    last.kind == new.kind
        && last.buttons == new.buttons
        && last.button == new.button
        && last.modifiers == new.modifiers
        && same_point
}

#[cfg(test)]
#[path = "relay_tests.rs"]
mod tests;
