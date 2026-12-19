//! One event of the calendar and the checks on what an event may hold: a title, a day
//! (`YYYY-MM-DD`), an optional start and end time (`HH:MM`; none is an all-day event) and an
//! optional note. An event read from the file keeps the keys it does not know, so a later
//! version's fields survive a write by this one.

use serde_json::{Map, Value, json};

/// The most characters of a title.
pub const MAX_TITLE: usize = 200;
/// The most characters of a note.
pub const MAX_NOTE: usize = 2000;
/// The keys this version reads; any other key of an event in the file is kept as it is.
const KNOWN: [&str; 6] = ["id", "title", "date", "start", "end", "note"];
/// The keys an event's fields take when they come from a view or a tool.
pub const FIELDS: [&str; 5] = ["title", "date", "start", "end", "note"];

#[derive(Debug, Clone, PartialEq)]
pub struct Event {
    pub id: String,
    pub title: String,
    /// `YYYY-MM-DD`.
    pub date: String,
    /// `HH:MM`; none for an all-day event.
    pub start: Option<String>,
    /// `HH:MM`, not before `start`; only with a start.
    pub end: Option<String>,
    pub note: Option<String>,
    /// Keys of the file this version does not know, written back unchanged.
    pub extra: Map<String, Value>,
}

/// An event's fields as given to `add` or `update`, checked.
#[derive(Debug, Clone, PartialEq)]
pub struct Fields {
    pub title: String,
    pub date: String,
    pub start: Option<String>,
    pub end: Option<String>,
    pub note: Option<String>,
}

impl Event {
    /// A new event with `id` and `fields`.
    pub fn new(id: String, fields: Fields) -> Event {
        let mut e = Event {
            id,
            title: String::new(),
            date: String::new(),
            start: None,
            end: None,
            note: None,
            extra: Map::new(),
        };
        e.set(fields);
        e
    }

    /// Replaces the fields, keeping the id and the unknown keys.
    pub fn set(&mut self, f: Fields) {
        self.title = f.title;
        self.date = f.date;
        self.start = f.start;
        self.end = f.end;
        self.note = f.note;
    }

    /// Whether it lasts the whole day (no start time).
    pub fn all_day(&self) -> bool {
        self.start.is_none()
    }

    /// The event as the file and the views hold it.
    pub fn to_json(&self) -> Value {
        let mut m = self.extra.clone();
        m.insert("id".into(), json!(self.id));
        m.insert("title".into(), json!(self.title));
        m.insert("date".into(), json!(self.date));
        for (key, value) in [("start", &self.start), ("end", &self.end), ("note", &self.note)] {
            match value {
                Some(v) => m.insert(key.into(), json!(v)),
                None => m.remove(key),
            };
        }
        Value::Object(m)
    }

    /// Reads an event of the file. `Err` says what is wrong with it, for the person.
    pub fn from_json(value: &Value) -> Result<Event, String> {
        let Some(m) = value.as_object() else {
            return Err("an event is not an object".into());
        };
        let id = match m.get("id").and_then(Value::as_str) {
            Some(id) if !id.trim().is_empty() => id.to_owned(),
            _ => return Err("an event has no id".into()),
        };
        let fields = Fields::read(m).map_err(|e| format!("event {id}: {e}"))?;
        let extra = m
            .iter()
            .filter(|(k, _)| !KNOWN.contains(&k.as_str()))
            .map(|(k, v)| (k.clone(), v.clone()))
            .collect();
        let mut e = Event::new(id, fields);
        e.extra = extra;
        Ok(e)
    }

    /// The order of the calendar: by day, all-day events first, then by start time and title.
    pub fn order_key(&self) -> (&str, u8, &str, &str) {
        (&self.date, u8::from(!self.all_day()), self.start.as_deref().unwrap_or(""), &self.title)
    }
}

impl Fields {
    /// Reads and checks the fields of `m` (other keys are not looked at).
    pub fn read(m: &Map<String, Value>) -> Result<Fields, String> {
        let text = |key: &str| -> Result<Option<String>, String> {
            match m.get(key) {
                None | Some(Value::Null) => Ok(None),
                Some(Value::String(s)) => Ok(Some(s.trim().to_owned()).filter(|s| !s.is_empty())),
                Some(_) => Err(format!("{key} must be text")),
            }
        };
        let title = text("title")?.ok_or("the title is empty")?;
        if title.chars().count() > MAX_TITLE {
            return Err(format!("the title is longer than {MAX_TITLE} characters"));
        }
        let date = text("date")?.ok_or("the date is missing")?;
        if !is_date(&date) {
            return Err(format!("the date {date} is not a day written YYYY-MM-DD"));
        }
        let start = text("start")?;
        let end = text("end")?;
        for t in [&start, &end].into_iter().flatten() {
            if !is_time(t) {
                return Err(format!("the time {t} is not written HH:MM (00:00 to 23:59)"));
            }
        }
        match (&start, &end) {
            (None, Some(_)) => return Err("an end time needs a start time".into()),
            (Some(s), Some(e)) if e < s => return Err(format!("it ends ({e}) before it starts ({s})")),
            _ => {}
        }
        let note = text("note")?;
        if note.as_ref().is_some_and(|n| n.chars().count() > MAX_NOTE) {
            return Err(format!("the note is longer than {MAX_NOTE} characters"));
        }
        Ok(Fields { title, date, start, end, note })
    }
}

/// Whether `s` is a real day written `YYYY-MM-DD` (years 1000 to 9999).
pub fn is_date(s: &str) -> bool {
    let b = s.as_bytes();
    if b.len() != 10 || b[4] != b'-' || b[7] != b'-' {
        return false;
    }
    let (Some(y), Some(m), Some(d)) = (digits(&s[0..4]), digits(&s[5..7]), digits(&s[8..10])) else {
        return false;
    };
    (1000..=9999).contains(&y) && (1..=12).contains(&m) && d >= 1 && d <= days_in_month(y, m)
}

/// Whether `s` is a time written `HH:MM`, from 00:00 to 23:59.
pub fn is_time(s: &str) -> bool {
    let b = s.as_bytes();
    if b.len() != 5 || b[2] != b':' {
        return false;
    }
    matches!((digits(&s[0..2]), digits(&s[3..5])), (Some(h), Some(m)) if h < 24 && m < 60)
}

/// The days of month `m` (1 to 12) of year `y`.
pub fn days_in_month(y: u32, m: u32) -> u32 {
    match m {
        2 if (y.is_multiple_of(4) && !y.is_multiple_of(100)) || y.is_multiple_of(400) => 29,
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    }
}

/// The number written by `s`, ASCII digits only.
fn digits(s: &str) -> Option<u32> {
    if s.is_empty() || !s.bytes().all(|c| c.is_ascii_digit()) {
        return None;
    }
    s.parse().ok()
}

#[cfg(test)]
#[path = "event_tests.rs"]
mod tests;
