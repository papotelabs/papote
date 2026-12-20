//! The Calendar's handlers and tools, on `papote-plugin-sdk`. The views call `list`, `add`,
//! `update` and `remove`; the Assistant has `list_events`, `add_event`, `update_event` and
//! `remove_event`. Each change is written to the file at once and every open view of the plugin
//! hears `changed` (the tab, the Dashboard panel), then reads again.

use crate::book::Book;
use crate::event::{self, Event, Fields};
use crate::store::{Loaded, Store};
use papote_plugin_sdk::{Args, Outbox, Plugin, RpcError, ToolCall, ToolResult};
use serde_json::{Value, json};

/// The event the views hear after a change (`CHANGED` in shared/model.ts).
pub const CHANGED: &str = "changed";
/// The most events a `list_events` answer lists.
pub const MAX_LISTED: usize = 500;

/// Makes the id of a new event.
pub type NewId = Box<dyn FnMut() -> String>;

pub struct Calendar {
    store: Store,
    new_id: NewId,
}

impl Calendar {
    pub fn new(store: Store, new_id: NewId) -> Calendar {
        Calendar { store, new_id }
    }

    /// The events from `from` to `to`, the file's version, and why it cannot be read if so.
    fn list(&self, params: &Value) -> Result<Value, String> {
        let (from, to) = range(params, false)?;
        Ok(match self.store.load()? {
            Loaded::Missing => json!({ "events": [], "version": "", "problem": null }),
            Loaded::Read { book, version } => {
                let events: Vec<Value> = book.between(from, to).into_iter().map(Event::to_json).collect();
                json!({ "events": events, "version": version, "problem": null })
            }
            Loaded::Unreadable { reason, version } => json!({ "events": [], "version": version, "problem": reason }),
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

    fn update(&mut self, params: &Value, out: &mut Outbox) -> Result<Value, String> {
        let fields = fields(params, &["id"])?;
        let id = id(params)?;
        self.change(out, |book, _| book.update(&id, fields).map(Event::to_json))
    }

    fn remove(&mut self, params: &Value, out: &mut Outbox) -> Result<Value, String> {
        Args::new(params).only(&["id"])?;
        let id = id(params)?;
        self.change(out, |book, _| book.remove(&id).map(|e| e.to_json()))
    }
}

/// The id of `params`.
fn id(params: &Value) -> Result<String, String> {
    Ok(Args::new(params).string("id")?.to_owned())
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
    format!(
        "{} {when}: {} (id {}){note}",
        s("date").unwrap_or(""),
        s("title").unwrap_or(""),
        s("id").unwrap_or("")
    )
}

const DATE: &str = "The day, YYYY-MM-DD.";
const TIME: &str = "HH:MM, 24-hour; leave out for an all-day event.";

fn field_schema(with_id: bool) -> Value {
    let mut props = json!({
        "title": { "type": "string", "maxLength": event::MAX_TITLE },
        "date": { "type": "string", "description": DATE },
        "start": { "type": "string", "description": TIME },
        "end": { "type": "string", "description": "HH:MM, not before start; only with a start." },
        "note": { "type": "string", "maxLength": event::MAX_NOTE },
    });
    let mut required = vec!["title", "date"];
    if with_id {
        props["id"] = json!({ "type": "string", "description": "The event's id, as list_events gives it." });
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
                "description": "Lists the events of the workspace's calendar from one day to another, both included, with their ids. Use it when the person asks what is planned.",
                "inputSchema": {
                    "type": "object",
                    "properties": { "from": { "type": "string", "description": DATE }, "to": { "type": "string", "description": DATE } },
                    "required": ["from", "to"],
                    "additionalProperties": false,
                },
            },
            {
                "name": "add_event",
                "description": "Adds an event to the workspace's calendar (.papote/calendar/events.json). Use it when the person asks to plan or note something on a day.",
                "inputSchema": field_schema(false),
            },
            {
                "name": "update_event",
                "description": "Replaces an event's title, day, times and note (fields left out are cleared, except the required ones). Use it when the person asks to move or change an event.",
                "inputSchema": field_schema(true),
            },
            {
                "name": "remove_event",
                "description": "Removes an event from the workspace's calendar by its id. Use it when the person asks to cancel or delete an event.",
                "inputSchema": {
                    "type": "object",
                    "properties": { "id": { "type": "string" } },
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
                if events.is_empty() {
                    return Ok(ToolResult::text("No event in that range."));
                }
                let mut lines: Vec<String> = events.iter().take(MAX_LISTED).map(line).collect();
                if events.len() > MAX_LISTED {
                    lines.push(format!("…and {} more: ask for a shorter range.", events.len() - MAX_LISTED));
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
