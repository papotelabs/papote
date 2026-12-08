//! The parameters of the input requests (build piece 3): `browser.click`, `.type`, `.press` and
//! `.wheel` (wiki: Browser plugin › 2. Agent tools).
//!
//! An input request names the element it acts on by a CSS `selector` or by what the element
//! shows: its visible `text` for `click`, `press` and `wheel`, its `label` for `type` (a field
//! shows no text of its own; `type`'s `text` is what to type). The engine sends
//! real input through CDP's `Input` domain, so the page sees trusted events.

use super::request::{check_query, fields_of};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use ts_rs::TS;

/// The longest text `type` takes, in characters.
pub const MAX_TYPED: usize = 100_000;
/// The longest key name `press` takes, in characters (`ArrowRight`, `KeyA`, `a`).
const MAX_KEY: usize = 32;
/// How long `press` holds its key when no `holdMs` is given: a quick tap.
pub const DEFAULT_HOLD_MS: u32 = 50;
/// The longest `press` may hold its key.
pub const MAX_HOLD_MS: u32 = 10_000;
/// The largest wheel delta of one step, in CSS pixels.
pub const MAX_DELTA: i32 = 3000;
/// The most wheel events one `wheel` sends.
pub const MAX_WHEEL_STEPS: u32 = 20;
/// How many wheel events `wheel` sends when no `steps` is given: enough for scroll chaining to
/// show, which starts only from the event after an inner scroller reaches its end.
pub const DEFAULT_WHEEL_STEPS: u32 = 3;

/// The element an input request acts on, as the params named it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Locator {
    /// A CSS selector matching exactly one element.
    Selector(String),
    /// The text the element shows (its `innerText`, a button's value, its `aria-label`),
    /// matched whole, whitespace collapsed; exactly one visible element must show it.
    Text(String),
    /// A field's label: its `<label>`, `aria-label`, `aria-labelledby` text or placeholder.
    Label(String),
}

/// A mouse button, as CDP names it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename = "BrowserMouseButton")]
pub enum MouseButton {
    /// The main button.
    #[default]
    Left,
    /// The context-menu button.
    Right,
    /// The wheel's button.
    Middle,
}

/// A modifier key held around `press`'s key, as `KeyboardEvent.getModifierState` names it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, TS)]
#[ts(export, rename = "BrowserModifier")]
pub enum Modifier {
    /// Alt (Option on a Mac).
    Alt,
    /// Control.
    Control,
    /// Meta (Windows, Command).
    Meta,
    /// Shift.
    Shift,
}

/// `browser.click`: one element, by `selector` or `text`, with a button.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[ts(export, rename = "BrowserClickParams")]
pub struct ClickParams {
    /// A CSS selector matching exactly one element.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub selector: Option<String>,
    /// Instead of `selector`: the text the element shows, whole.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub text: Option<String>,
    /// `left` when absent.
    #[serde(default)]
    #[ts(as = "Option<MouseButton>", optional)]
    pub button: MouseButton,
}

impl ClickParams {
    /// The element to click. Always `Some` once parsed.
    pub fn locator(&self) -> Option<Locator> {
        locator(&self.selector, &self.text, Locator::Text)
    }
}

/// `browser.type`: text into one field (an input, a textarea, a contenteditable element), by
/// `selector` or `label`, replacing what it holds unless `clear` is false.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[ts(export, rename = "BrowserTypeParams")]
pub struct TypeParams {
    /// A CSS selector matching exactly one field.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub selector: Option<String>,
    /// Instead of `selector`: the field's label, placeholder or `aria-label`, whole.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub label: Option<String>,
    /// What to type; never echoed back. Empty with `clear` empties the field.
    pub text: String,
    /// Empty the field first (replace); `false` types after what it holds (append). `true` when
    /// absent.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub clear: Option<bool>,
    /// Press Enter after the text.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    #[ts(as = "Option<bool>", optional)]
    pub submit: bool,
}

impl TypeParams {
    /// The field to type into. Always `Some` once parsed.
    pub fn locator(&self) -> Option<Locator> {
        locator(&self.selector, &self.label, Locator::Label)
    }

    /// Whether to empty the field first, its default filled in.
    pub fn clear(&self) -> bool {
        self.clear.unwrap_or(true)
    }
}

/// `browser.press`: one key, down and up as a keyboard sends it, with modifiers held around it
/// and held `holdMs`, for a page that reads keys itself (a game, shortcuts). Sent to the element
/// named (focused first; `selector: "body"` takes focus off any field), else to what has focus.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[ts(export, rename = "BrowserPressParams")]
pub struct PressParams {
    /// The element to focus first: a CSS selector matching exactly one element.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub selector: Option<String>,
    /// Instead of `selector`: the text the element to focus shows, whole.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub text: Option<String>,
    /// The key, on a US keyboard: a character (`a`, `A`, `1`, `!`, a space), a name (`Enter`,
    /// `Space`, `ArrowLeft`, `Escape`, `F5`, `Shift`…; any case) or a `KeyboardEvent.code`
    /// (`KeyA`, `Digit1`).
    pub key: String,
    /// Held down before the key, in this order, and released after it in reverse.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[ts(as = "Option<Vec<Modifier>>", optional)]
    pub modifiers: Vec<Modifier>,
    /// How long the key stays down, in ms (default 50, at most 10 000).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub hold_ms: Option<u32>,
}

impl PressParams {
    /// The element to focus first, when one is named.
    pub fn locator(&self) -> Option<Locator> {
        locator(&self.selector, &self.text, Locator::Text)
    }

    /// How long the key is held, its default filled in.
    pub fn hold_ms(&self) -> u32 {
        self.hold_ms.unwrap_or(DEFAULT_HOLD_MS)
    }
}

/// `browser.wheel`: real mouse-wheel events at one element (the centre of its part inside the
/// window; nothing is scrolled into view first) or at a point, `steps` times.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[ts(export, rename = "BrowserWheelParams")]
pub struct WheelParams {
    /// A CSS selector matching exactly one element.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub selector: Option<String>,
    /// Instead of `selector`: the text the element shows, whole.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub text: Option<String>,
    /// Instead of an element: the point's distance from the window's left edge, in CSS pixels,
    /// with `y`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub x: Option<f64>,
    /// With `x`: from the window's top edge.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub y: Option<f64>,
    /// Pixels a step, positive rightward.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub delta_x: Option<i32>,
    /// Pixels a step, positive downward; one notch of a mouse wheel is about 100.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub delta_y: Option<i32>,
    /// How many wheel events (default 3, at most 20).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub steps: Option<u32>,
}

/// Where `wheel` sends its events, checked.
#[derive(Debug, Clone, PartialEq)]
pub enum WheelAt {
    /// Over an element.
    Element(Locator),
    /// At a point of the window, in CSS pixels.
    Point {
        /// From the left edge.
        x: f64,
        /// From the top edge.
        y: f64,
    },
}

impl WheelParams {
    /// Where the events go. Always `Some` once parsed.
    pub fn at(&self) -> Option<WheelAt> {
        match (
            locator(&self.selector, &self.text, Locator::Text),
            self.x,
            self.y,
        ) {
            (Some(element), None, None) => Some(WheelAt::Element(element)),
            (None, Some(x), Some(y)) => Some(WheelAt::Point { x, y }),
            _ => None,
        }
    }

    /// How many events, its default filled in.
    pub fn steps(&self) -> u32 {
        self.steps.unwrap_or(DEFAULT_WHEEL_STEPS)
    }
}

/// The locator of `selector` or `other`, when exactly one is given.
pub(super) fn locator(
    selector: &Option<String>,
    other: &Option<String>,
    make: fn(String) -> Locator,
) -> Option<Locator> {
    match (selector, other) {
        (Some(s), None) => Some(Locator::Selector(s.clone())),
        (None, Some(t)) => Some(make(t.clone())),
        _ => None,
    }
}

/// Checks a locator's fields: exactly one when `required`, at most one otherwise, each within
/// bounds.
pub(super) fn check_locator(
    selector: &Option<String>,
    (name, other): (&str, &Option<String>),
    required: bool,
) -> Result<(), String> {
    match (selector, other) {
        (Some(_), Some(_)) => return Err(format!("give `selector` or `{name}`, not both")),
        (None, None) if required => return Err(format!("give `selector` or `{name}`")),
        _ => {}
    }
    if let Some(s) = selector {
        check_query("selector", s)?;
    }
    if let Some(t) = other {
        check_query(name, t)?;
    }
    Ok(())
}

pub(super) fn parse_click(fields: Map<String, Value>) -> Result<ClickParams, String> {
    let params: ClickParams = fields_of(fields)?;
    check_locator(&params.selector, ("text", &params.text), true)?;
    Ok(params)
}

pub(super) fn parse_type(fields: Map<String, Value>) -> Result<TypeParams, String> {
    let params: TypeParams = fields_of(fields)?;
    check_locator(&params.selector, ("label", &params.label), true)?;
    if params.text.chars().count() > MAX_TYPED {
        return Err(format!("text holds more than {MAX_TYPED} characters"));
    }
    if params.text.is_empty() && !params.clear() && !params.submit {
        return Err("nothing to do: give `text`, or `clear` or `submit`".into());
    }
    Ok(params)
}

pub(super) fn parse_press(fields: Map<String, Value>) -> Result<PressParams, String> {
    let params: PressParams = fields_of(fields)?;
    check_locator(&params.selector, ("text", &params.text), false)?;
    if params.key.is_empty() || params.key.chars().count() > MAX_KEY {
        return Err(format!("key must be 1 to {MAX_KEY} characters"));
    }
    check_modifiers(&params.modifiers)?;
    if params.hold_ms.is_some_and(|ms| ms > MAX_HOLD_MS) {
        return Err(format!("holdMs must be 0 to {MAX_HOLD_MS}"));
    }
    Ok(params)
}

/// Refuses a list of modifiers that names one twice: shared by `press` and the person's relayed
/// input (`screencast/relay.rs`).
pub(super) fn check_modifiers(modifiers: &[Modifier]) -> Result<(), String> {
    match modifiers
        .iter()
        .enumerate()
        .find(|(i, m)| modifiers[..*i].contains(m))
    {
        Some((_, m)) => Err(format!("the modifier {m:?} is named twice")),
        None => Ok(()),
    }
}

pub(super) fn parse_wheel(fields: Map<String, Value>) -> Result<WheelParams, String> {
    let params: WheelParams = fields_of(fields)?;
    let named = params.selector.is_some() || params.text.is_some();
    match (named, params.x, params.y) {
        (true, None, None) => check_locator(&params.selector, ("text", &params.text), true)?,
        (false, Some(x), Some(y)) => {
            if !(x.is_finite() && y.is_finite() && x >= 0.0 && y >= 0.0) {
                return Err("x and y must be 0 or more".into());
            }
        }
        _ => return Err("give `selector`, `text`, or `x` and `y`".into()),
    }
    for (name, delta) in [("deltaX", params.delta_x), ("deltaY", params.delta_y)] {
        if delta.is_some_and(|d| !(-MAX_DELTA..=MAX_DELTA).contains(&d)) {
            return Err(format!("{name} must be -{MAX_DELTA} to {MAX_DELTA}"));
        }
    }
    if params.delta_x.unwrap_or(0) == 0 && params.delta_y.unwrap_or(0) == 0 {
        return Err("give a `deltaY` or a `deltaX` that is not 0".into());
    }
    if params
        .steps
        .is_some_and(|s| !(1..=MAX_WHEEL_STEPS).contains(&s))
    {
        return Err(format!("steps must be 1 to {MAX_WHEEL_STEPS}"));
    }
    Ok(params)
}
