//! The Calendar's handlers and tools, on `papote-plugin-sdk`. The views call `list`, `add`,
//! `update` and `remove`; the Assistant has `list_events`, `add_event`, `update_event` and
//! `remove_event`. Each change is written to the file at once and every open view of the plugin
//! hears `changed` (the tab, the Dashboard panel), then reads again.

use crate::book::{Book, Occurrence};
use crate::event::{self, Event, Fields};
use crate::repeat::{self, Every, Repeat};
use crate::store::{Loaded, Store};
use papote_plugin_sdk::{Args, Outbox, Plugin, RpcError, ToolCall, ToolResult};
use serde_json::{Value, json};

/// The event the views hear after a change (`CHANGED` in shared/model.ts).
pub const CHANGED: &str = "changed";
/// The most events a `list_events` answer lists.
pub const MAX_LISTED: usize = 500;
/// The most days of events a `list` answer holds; the days after them are counted in its `more`.
/// As many as the file holds events, so a calendar without repeats is never cut by it.
pub const MAX_OCCURRENCES: usize = crate::book::MAX_EVENTS;
/// The most bytes of events, as JSON, a `list` answer holds: half the 4 MiB an answer may take.
/// Each day of a repeating event carries its title and note again, so a count alone does not bound
/// the answer; the file itself is at most 1 MiB, so one without repeats always fits.
pub const MAX_LIST_BYTES: usize = 2 * 1024 * 1024;

/// Makes the id of a new event.
pub type NewId = Box<dyn FnMut() -> String>;

pub struct Calendar {
    store: Store,
    new_id: NewId,
}

/// The first of `all` as the views get them, within [`MAX_OCCURRENCES`] and [`MAX_LIST_BYTES`],
/// and how many later ones were left out.
fn listed(all: &[Occurrence<'_>]) -> (Vec<Value>, usize) {
    let mut events = Vec::new();
    let mut bytes = 0;
    for occurrence in all.iter().take(MAX_OCCURRENCES) {
        let event = occurrence.to_json();
        // Its JSON text and the comma after it.
        bytes += event.to_string().len() + 1;
        if bytes > MAX_LIST_BYTES {
            break;
        }
        events.push(event);
    }
    let more = all.len() - events.len();
    (events, more)
}

impl Calendar {
    pub fn new(store: Store, new_id: NewId) -> Calendar {
        Calendar { store, new_id }
    }

    /// The events from `from` to `to` in order, how many later ones were left out (`more`: the
    /// answer holds at most [`MAX_OCCURRENCES`] and [`MAX_LIST_BYTES`]), the file's version, and
    /// why it cannot be read if so.
    fn list(&self, params: &Value) -> Result<Value, String> {
        let (from, to) = range(params, false)?;
        Ok(match self.store.load()? {
            Loaded::Missing => json!({ "events": [], "more": 0, "version": "", "problem": null }),
            Loaded::Read { book, version } => {
                let (events, more) = listed(&book.between(from, to));
                json!({ "events": events, "more": more, "version": version, "problem": null })
            }
            Loaded::Unreadable { reason, version } => json!({ "events": [], "more": 0, "version": version, "problem": reason }),
        })
    }

    /// Reads the file, changes it with `change`, writes it, and tells the views.
    fn change<T>(&mut self, out: &mut Outbox, change: impl FnOnce(&mut Book, &mut NewId) -> Result<T, String>) -> Result<T, String> {
        let mut book = self.store.load_for_change()?;
        let answer = change(&mut book, &mut self.new_id)?;
        let version = self.store.save(&book)?;
        out.event(CHANGED, json!({ "version": version }));
        Ok(answer)
    }

    fn add(&mut self, params: &Value, out: &mut Outbox) -> Result<Value, String> {
        let fields = fields(params, &[])?;
        self.change(out, |book, new_id| book.add(new_id(), fields).map(Event::to_json))
    }

    /// Changes an event and all its repeats, or with `occurrence` only that day of a repeating one.
    fn update(&mut self, params: &Value, out: &mut Outbox) -> Result<Value, String> {
        let fields = fields(params, &["id", "occurrence"])?;
        let id = id(params)?;
        match occurrence(params)? {
            None => self.change(out, |book, _| book.update(&id, fields).map(Event::to_json)),
            Some(day) => self.change(out, |book, new_id| book.detach(&id, &day, new_id(), fields).map(Event::to_json)),
        }
    }

    /// Deletes an event and all its repeats, or with `occurrence` only that day of a repeating one.
    fn remove(&mut self, params: &Value, out: &mut Outbox) -> Result<Value, String> {
        Args::new(params).only(&["id", "occurrence"])?;
        let id = id(params)?;
        match occurrence(params)? {
            None => self.change(out, |book, _| book.remove(&id).map(|e| e.to_json())),
            Some(day) => self.change(out, |book, _| book.skip(&id, &day).map(|e| e.on(&day))),
        }
    }
}

/// The id of `params`.
fn id(params: &Value) -> Result<String, String> {
    Ok(Args::new(params).string("id")?.to_owned())
}

/// The day of `params`' `occurrence`, if given.
fn occurrence(params: &Value) -> Result<Option<String>, String> {
    match Args::new(params).opt_string("occurrence")? {
        Some(d) if event::is_date(d) => Ok(Some(d.to_owned())),
        Some(d) => Err(format!("occurrence {d} is not a day written YYYY-MM-DD")),
        None => Ok(None),
    }
}

/// The event's fields of `params`, which may hold `also` besides.
fn fields(params: &Value, also: &[&str]) -> Result<Fields, String> {
    let known: Vec<&str> = event::FIELDS.iter().chain(also).copied().collect();
    Args::new(params).only(&known)?;
    Fields::read(params.as_object().ok_or("the arguments are not an object")?)
}

/// `from` and `to` of `params`, days `YYYY-MM-DD`, `from` not after `to`; both required or not.
fn range(params: &Value, required: bool) -> Result<(Option<&str>, Option<&str>), String> {
    let a = Args::new(params);
    a.only(&["from", "to"])?;
    let (from, to) = if required {
        (Some(a.string("from")?), Some(a.string("to")?))
    } else {
        (a.opt_string("from")?, a.opt_string("to")?)
    };
    for d in [from, to].into_iter().flatten() {
        if !event::is_date(d) {
            return Err(format!("{d} is not a day written YYYY-MM-DD"));
        }
    }
    if let (Some(f), Some(t)) = (from, to)
        && f > t
    {
        return Err(format!("from ({f}) is after to ({t})"));
    }
    Ok((from, to))
}

/// One line of an event for the Assistant.
fn line(e: &Value) -> String {
    let s = |k: &str| e.get(k).and_then(Value::as_str);
    let when = match (s("start"), s("end")) {
        (Some(a), Some(b)) => format!("{a}–{b}"),
        (Some(a), None) => a.to_owned(),
        _ => "all day".to_owned(),
    };
    let note = s("note").map(|n| format!(" — {n}")).unwrap_or_default();
    let repeats = e
        .get("repeat")
        .and_then(|r| Repeat::read(r, s("first").or(s("date")).unwrap_or("")).ok())
        .map(|r| format!(", repeats {}", r.describe()))
        .unwrap_or_default();
    format!(
        "{} {when}: {} (id {}{repeats}){note}",
        s("date").unwrap_or(""),
        s("title").unwrap_or(""),
        s("id").unwrap_or("")
    )
}

const DATE: &str = "The day, YYYY-MM-DD.";
const TIME: &str = "HH:MM, 24-hour; leave out for an all-day event.";
const OCCURRENCE: &str = "Only for a repeating event: the one day (YYYY-MM-DD, as list_events lists it) to change or delete; the other repeats stay. Leave out to change or delete the event and all its repeats.";

fn repeat_schema() -> Value {
    json!({
        "type": "object",
        "description": "Makes the event repeat from its date on; leave out for a one-day event. A monthly repeat on the 31st skips shorter months.",
        "properties": {
            "every": { "type": "string", "enum": Every::NAMES },
            "interval": { "type": "integer", "minimum": 1, "maximum": repeat::MAX_INTERVAL, "description": "Every N days, weeks, months or years; 1 when left out." },
            "until": { "type": "string", "description": "The last day it may repeat on, YYYY-MM-DD. Not with count." },
            "count": { "type": "integer", "minimum": 1, "maximum": repeat::MAX_COUNT, "description": "How many times it happens, the first included. Not with until." },
        },
        "required": ["every"],
        "additionalProperties": false,
    })
}

fn field_schema(with_id: bool) -> Value {
    let mut props = json!({
        "title": { "type": "string", "maxLength": event::MAX_TITLE },
        "date": { "type": "string", "description": DATE },
        "start": { "type": "string", "description": TIME },
        "end": { "type": "string", "description": "HH:MM, not before start; only with a start." },
        "note": { "type": "string", "maxLength": event::MAX_NOTE },
        "repeat": repeat_schema(),
    });
    let mut required = vec!["title", "date"];
    if with_id {
        props["id"] = json!({ "type": "string", "description": "The event's id, as list_events gives it." });
        props["date"] = json!({ "type": "string", "description": "The day, YYYY-MM-DD; for all the repeats of a repeating event, its first day." });
        props["occurrence"] = json!({ "type": "string", "description": OCCURRENCE });
        required.insert(0, "id");
    }
    json!({ "type": "object", "properties": props, "required": required, "additionalProperties": false })
}

impl Plugin for Calendar {
    const NAME: &'static str = "calendar";
    const VERSION: &'static str = env!("CARGO_PKG_VERSION");

    fn tools(&self) -> Value {
        json!([
            {
                "name": "list_events",
                "description": "Lists the events of the workspace's calendar from one day to another, both included, with their ids; a repeating event is listed on each day it falls on, with the same id. Use it when the person asks what is planned.",
                "inputSchema": {
                    "type": "object",
                    "properties": { "from": { "type": "string", "description": DATE }, "to": { "type": "string", "description": DATE } },
                    "required": ["from", "to"],
                    "additionalProperties": false,
                },
            },
            {
                "name": "add_event",
                "description": "Adds an event, one-day or repeating, to the workspace's calendar (.papote/calendar/events.json). Use it when the person asks to plan or note something on a day, or something that comes back.",
                "inputSchema": field_schema(false),
            },
            {
                "name": "update_event",
                "description": "Replaces an event's title, day, times, note and repeat (fields left out are cleared, except the required ones), for all its repeats or, with occurrence, for that one day. Use it when the person asks to move or change an event.",
                "inputSchema": field_schema(true),
            },
            {
                "name": "remove_event",
                "description": "Removes an event from the workspace's calendar by its id, with all its repeats or, with occurrence, only that day. Use it when the person asks to cancel or delete an event.",
                "inputSchema": {
                    "type": "object",
                    "properties": { "id": { "type": "string" }, "occurrence": { "type": "string", "description": OCCURRENCE } },
                    "required": ["id"],
                    "additionalProperties": false,
                },
            },
        ])
    }

    fn call_tool(&mut self, call: ToolCall<'_>, out: &mut Outbox) -> Result<ToolResult, String> {
        let args = call.arguments;
        match call.name {
            "list_events" => {
                range(args, true)?;
                let answer = self.list(args)?;
                if let Some(problem) = answer["problem"].as_str() {
                    return Err(format!("{} cannot be read: {problem}", crate::store::SHOWN));
                }
                let events = answer["events"].as_array().cloned().unwrap_or_default();
                // What `list` itself left out, and what is past the lines listed here.
                let cut = answer["more"].as_u64().map_or(0, |n| usize::try_from(n).unwrap_or(usize::MAX));
                let more = events.len().saturating_sub(MAX_LISTED).saturating_add(cut);
                if events.is_empty() && more == 0 {
                    return Ok(ToolResult::text("No event in that range."));
                }
                let mut lines: Vec<String> = events.iter().take(MAX_LISTED).map(line).collect();
                if more > 0 {
                    lines.push(format!("…and {more} more: ask for a shorter range."));
                }
                Ok(ToolResult::text(lines.join("\n")))
            }
            "add_event" => self.add(args, out).map(|e| ToolResult::text(format!("Added: {}", line(&e)))),
            "update_event" => self.update(args, out).map(|e| ToolResult::text(format!("Changed: {}", line(&e)))),
            "remove_event" => self.remove(args, out).map(|e| ToolResult::text(format!("Removed: {}", line(&e)))),
            other => Err(format!("Unknown tool {other}.")),
        }
    }

    fn handle(&mut self, method: &str, params: &Value, out: &mut Outbox) -> Result<Value, RpcError> {
        match method {
            "list" => {
                range(params, false).map_err(RpcError::invalid_params)?;
                self.list(params).map_err(RpcError::failed)
            }
            "add" => self.add(params, out).map_err(RpcError::failed),
            "update" => self.update(params, out).map_err(RpcError::failed),
            "remove" => self.remove(params, out).map_err(RpcError::failed),
            _ => Err(RpcError::no_method(method)),
        }
    }
}

#[cfg(test)]
#[path = "plugin_tests.rs"]
mod tests;
