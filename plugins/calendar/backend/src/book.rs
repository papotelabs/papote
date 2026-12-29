//! The content of `.papote/calendar/events.json`: `{ "version": 1, "events": [ … ] }`. `version`
//! is the file's format, so a later Calendar can change it: a file of a newer format is read by
//! no older one and never written over. Keys this version does not know, at the top and in each
//! event, are written back unchanged. A repeat rule (`repeat`, `except`) did not need a new
//! format: an older Calendar keeps them as unknown keys and shows the event on its first day.

use crate::event::{Event, Fields, MAX_EXCEPT};
use serde_json::{Map, Value, json};

/// The format this version reads and writes.
pub const FORMAT: u64 = 1;
/// The most events the file holds.
pub const MAX_EVENTS: usize = 5000;
/// The key of a day changed alone ([`Book::detach`]) naming the repeating event it came from, so
/// removing that event removes it too. Kept as an unknown key by the event.
const OF: &str = "of";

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

/// One day of an event: its own day, or one of its repeats.
#[derive(Debug, PartialEq)]
pub struct Occurrence<'a> {
    pub event: &'a Event,
    pub date: String,
}

impl Occurrence<'_> {
    /// As the views and the Assistant get it ([`Event::on`]).
    pub fn to_json(&self) -> Value {
        self.event.on(&self.date)
    }
}

impl Book {
    /// The days of the events from `from` to `to` (days `YYYY-MM-DD`, both included), in order.
    /// Either may be open; with no `to`, a repeating event is listed once, on its first day.
    pub fn between(&self, from: Option<&str>, to: Option<&str>) -> Vec<Occurrence<'_>> {
        let mut out = Vec::new();
        for event in &self.events {
            let days = match to {
                Some(t) => event.days(from.unwrap_or(&event.date), t),
                None => from.is_none_or(|f| event.date.as_str() >= f).then(|| event.date.clone()).into_iter().collect(),
            };
            out.extend(days.into_iter().map(|date| Occurrence { event, date }));
        }
        out.sort_by(|a, b| a.event.order_key(&a.date).cmp(&b.event.order_key(&b.date)));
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

    /// Changes the event `id` (all its repeats).
    pub fn update(&mut self, id: &str, fields: Fields) -> Result<&Event, String> {
        let e = self.events.iter_mut().find(|e| e.id == id).ok_or_else(|| gone(id))?;
        e.set(fields);
        Ok(e)
    }

    /// Removes the event `id` (all its repeats, the days changed alone included), answering it.
    pub fn remove(&mut self, id: &str) -> Result<Event, String> {
        let at = self.events.iter().position(|e| e.id == id).ok_or_else(|| gone(id))?;
        let removed = self.events.remove(at);
        self.events.retain(|e| e.extra.get(OF).and_then(Value::as_str) != Some(id));
        Ok(removed)
    }

    /// Skips the day `day` of the repeating event `id`, answering the event.
    pub fn skip(&mut self, id: &str, day: &str) -> Result<&Event, String> {
        let e = self.events.iter_mut().find(|e| e.id == id).ok_or_else(|| gone(id))?;
        if e.repeat.is_none() {
            return Err(format!("event {id} does not repeat: change or delete the event itself"));
        }
        if !e.falls_on(day) {
            return Err(format!("event {id} does not fall on {day}"));
        }
        if e.except.len() >= MAX_EXCEPT {
            return Err(format!("event {id} already skips {MAX_EXCEPT} days, the most it keeps"));
        }
        let at = e.except.partition_point(|d| d.as_str() < day);
        e.except.insert(at, day.to_owned());
        Ok(e)
    }

    /// Changes only the day `day` of the repeating event `id`: that day is skipped and an event of
    /// its own, `fields` with `new_id`, takes its place. Answers the new event.
    pub fn detach(&mut self, id: &str, day: &str, new_id: String, fields: Fields) -> Result<&Event, String> {
        if fields.repeat.is_some() {
            return Err("a change to one day cannot repeat: change all its repeats instead".into());
        }
        if self.events.len() >= MAX_EVENTS {
            return Err(format!("the calendar already holds {MAX_EVENTS} events, the most it keeps; remove some first"));
        }
        self.skip(id, day)?;
        let at = self.events.len();
        self.add(new_id, fields)?;
        self.events[at].extra.insert(OF.into(), json!(id));
        Ok(&self.events[at])
    }

    /// The file's text: pretty JSON ending with a new line, the events in calendar order.
    pub fn to_text(&self) -> String {
        let mut m = self.extra.clone();
        m.insert("version".into(), json!(FORMAT));
        let mut events: Vec<&Event> = self.events.iter().collect();
        events.sort_by(|a, b| a.order_key(&a.date).cmp(&b.order_key(&b.date)));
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
