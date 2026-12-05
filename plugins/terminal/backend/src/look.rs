//! The terminal's look and feel for the tab's `ui-terminal` (wiki: Terminal widget, The node): the
//! plugin's settings that the widget takes as props, under the props' names. A view gets no
//! settings of its own, so the tab asks the `look` handler, and every running view hears the
//! `look` event when the person changes one.
//!
//! Only a value of the setting's type is passed on; the widget clamps the numbers itself. An empty
//! `fontFamily` is left out, so the widget keeps Papote's code font. `screenReader` has no prop on
//! the widget and is not passed on. `closeOnExit` is passed on too, for the tab and not the widget
//! (the view takes it out of the props).

use serde_json::{Map, Value};

/// The view event every running view of the plugin gets when the look changed.
pub const EVENT: &str = "look";

/// What a setting gives the widget: the setting's key, the prop's name and the JSON type it must be.
const PROPS: &[(&str, &str, Kind)] = &[
    ("fontSize", "fontSize", Kind::Number),
    ("fontFamily", "fontFamily", Kind::Text),
    ("cursorStyle", "cursorStyle", Kind::Text),
    ("cursorBlink", "cursorBlink", Kind::Flag),
    ("scrollbackLines", "scrollback", Kind::Number),
    ("bell", "bell", Kind::Text),
    ("copyOnSelect", "copyOnSelect", Kind::Flag),
    ("warnMultilinePaste", "warnMultilinePaste", Kind::Flag),
    // Not a widget prop: the tab itself closes a session whose shell exited, by this rule.
    ("closeOnExit", "closeOnExit", Kind::Text),
];

#[derive(Clone, Copy)]
enum Kind {
    Number,
    Text,
    Flag,
}

impl Kind {
    fn fits(self, value: &Value) -> bool {
        match self {
            Kind::Number => value.as_f64().is_some_and(f64::is_finite),
            Kind::Text => value.as_str().is_some_and(|s| !s.trim().is_empty()),
            Kind::Flag => value.is_boolean(),
        }
    }
}

/// The widget's props from the resolved settings: an object, empty until Papote sent them.
pub fn of(settings: &Value) -> Value {
    let mut props = Map::new();
    for (key, prop, kind) in PROPS {
        if let Some(value) = settings.get(key).filter(|v| kind.fits(v)) {
            props.insert((*prop).to_owned(), value.clone());
        }
    }
    Value::Object(props)
}
