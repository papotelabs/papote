//! The content of `.papote/calendar/events.json`: `{ "version": 1, "events": [ … ] }`. `version`
//! is the file's format, so a later Calendar can change it: a file of a newer format is read by
//! no older one and never written over. Keys this version does not know, at the top and in each
//! event, are written back unchanged.

use crate::event::{Event, Fields};
use serde_json::{Map, Value, json};

/// The format this version reads and writes.
pub const FORMAT: u64 = 1;
/// The most events the file holds.
pub const MAX_EVENTS: usize = 5000;

/// Why the file's text cannot be used.
#[derive(Debug, PartialEq)]
pub enum Unreadable {
    /// For the person: "it is not valid JSON (…)".
    Invalid(String),
    /// Written by a newer Calendar, in this format.
    Newer(u64),
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Book {
    pub events: Vec<Event>,
    /// Top-level keys this version does not know.
    pub extra: Map<String, Value>,
}

impl Book {
    /// The events from `from` to `to` (days `YYYY-MM-DD`, both included; either open), in order.
    pub fn between(&self, from: Option<&str>, to: Option<&str>) -> Vec<&Event> {
        let mut out: Vec<&Event> = self
            .events
            .iter()
            .filter(|e| from.is_none_or(|f| e.date.as_str() >= f) && to.is_none_or(|t| e.date.as_str() <= t))
            .collect();
        out.sort_by(|a, b| a.order_key().cmp(&b.order_key()));
        out
    }

    /// Adds an event with `id`; refused past [`MAX_EVENTS`].
    pub fn add(&mut self, id: String, fields: Fields) -> Result<&Event, String> {
        if self.events.len() >= MAX_EVENTS {
            return Err(format!("the calendar already holds {MAX_EVENTS} events, the most it keeps; remove some first"));
        }
        self.events.push(Event::new(id, fields));
        Ok(self.events.last().expect("just pushed"))
    }

    /// Changes the event `id`.
    pub fn update(&mut self, id: &str, fields: Fields) -> Result<&Event, String> {
        let e = self.events.iter_mut().find(|e| e.id == id).ok_or_else(|| gone(id))?;
        e.set(fields);
        Ok(e)
    }

    /// Removes the event `id`, answering it.
    pub fn remove(&mut self, id: &str) -> Result<Event, String> {
        let at = self.events.iter().position(|e| e.id == id).ok_or_else(|| gone(id))?;
        Ok(self.events.remove(at))
    }

    /// The file's text: pretty JSON ending with a new line, the events in calendar order.
    pub fn to_text(&self) -> String {
        let mut m = self.extra.clone();
        m.insert("version".into(), json!(FORMAT));
        let mut events: Vec<&Event> = self.events.iter().collect();
        events.sort_by(|a, b| a.order_key().cmp(&b.order_key()));
        m.insert("events".into(), Value::Array(events.into_iter().map(Event::to_json).collect()));
        let mut text = serde_json::to_string_pretty(&Value::Object(m)).expect("a JSON value always serialises");
        text.push('\n');
        text
    }
}

fn gone(id: &str) -> String {
    format!("there is no event {id}: it may have been removed")
}

/// Reads the file's text.
pub fn parse(text: &str) -> Result<Book, Unreadable> {
    let value: Value = serde_json::from_str(text).map_err(|e| Unreadable::Invalid(format!("it is not valid JSON ({e})")))?;
    let Value::Object(mut m) = value else {
        return Err(Unreadable::Invalid("it is not a JSON object".into()));
    };
    match m.remove("version").as_ref().map(Value::as_u64) {
        Some(Some(FORMAT)) => {}
        Some(Some(n)) if n > FORMAT => return Err(Unreadable::Newer(n)),
        _ => return Err(Unreadable::Invalid(format!("its \"version\" is not {FORMAT}"))),
    }
    let events = match m.remove("events") {
        None => Vec::new(),
        Some(Value::Array(items)) => items.iter().map(Event::from_json).collect::<Result<Vec<_>, _>>().map_err(Unreadable::Invalid)?,
        Some(_) => return Err(Unreadable::Invalid("its \"events\" is not a list".into())),
    };
    if events.len() > MAX_EVENTS {
        return Err(Unreadable::Invalid(format!("it holds more than {MAX_EVENTS} events")));
    }
    let mut seen = std::collections::HashSet::new();
    if let Some(e) = events.iter().find(|e| !seen.insert(e.id.as_str())) {
        return Err(Unreadable::Invalid(format!("two events have the id {}", e.id)));
    }
    Ok(Book { events, extra: m })
}

#[cfg(test)]
#[path = "book_tests.rs"]
mod tests;
