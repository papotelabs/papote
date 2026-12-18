//! The Assistant's 13 tools (wiki: Dashboard plugin › Tools for the Assistant): their schemas for
//! `tools/list`, and what each does with the file. Two read; eleven change it, each sized in the
//! manifest's `tools` map (`medium`, or `large` for a removal). Every result is JSON text for the
//! model; a refusal is a result with `isError`.

use crate::args::{int_u32, opt_height, opt_u32};
use crate::model::{self, BY_TAG, Book, Height, NEEDS_YOU, NOTE, OWN, SPEND, TODOS, WORKING};
use crate::ops::{self, Limits, NewPanel};
use papote_plugin_sdk::Args;
use serde_json::{Value, json};

fn id(desc: &str) -> Value {
    json!({ "type": "string", "description": desc })
}

fn tool(name: &str, description: &str, properties: Value, required: &[&str]) -> Value {
    json!({
        "name": name,
        "description": description,
        "inputSchema": { "type": "object", "properties": properties, "required": required, "additionalProperties": false },
    })
}

/// The tools' names, descriptions and argument schemas.
pub fn tools() -> Value {
    let dashboard = id("A dashboard's id (d_…), from list_dashboards.");
    let panel = id("A panel's id (p_…), from get_dashboard.");
    let version = id("Optional: the version get_dashboard answered; refused when the file changed since.");
    let height = json!({ "type": ["integer", "string"], "description": "\"fit\" (its content) or 1 to 8 rows." });
    json!([
        tool(
            "list_dashboards",
            "Lists this workspace's dashboards: id, name, icon and how many panels.",
            json!({}),
            &[]
        ),
        tool(
            "get_dashboard",
            "One dashboard with its panels: place (column 1-4, row), size (width 1-4 columns, height \"fit\" or 1-8 rows) and config. A Note's text and a Todos panel's items are in its config.",
            json!({ "dashboard": dashboard }),
            &["dashboard"],
        ),
        tool(
            "create_dashboard",
            "Creates an empty dashboard after the others.",
            json!({ "name": id("Its name."), "icon": id("A Lucide icon name, such as layout-dashboard or house.") }),
            &["name"],
        ),
        tool(
            "rename_dashboard",
            "Renames a dashboard or changes its icon.",
            json!({ "dashboard": dashboard, "name": id("The new name."), "icon": id("A Lucide icon name."), "version": version }),
            &["dashboard"],
        ),
        tool(
            "delete_dashboard",
            "Deletes a dashboard with its panels, their notes and todo lists. The last dashboard cannot be deleted.",
            json!({ "dashboard": dashboard, "version": version }),
            &["dashboard"],
        ),
        tool(
            "add_panel",
            "Adds a panel: plugin \"dashboard\" with panel \"note\", \"todos\", or one of the conversation panels \"needs-you\", \"working\", \"spend\", \"by-tag\", or a panel another plugin lends (plugin and panel id). Without a place, the first empty slot it fits; without a size, the panel's own.",
            json!({
                "dashboard": dashboard, "plugin": id("The lending plugin's id, or \"dashboard\"."), "panel": id("The panel's id in that plugin."),
                "column": { "type": "integer", "minimum": 1, "maximum": 4 }, "row": { "type": "integer", "minimum": 1 },
                "width": { "type": "integer", "minimum": 1, "maximum": 4 }, "height": height, "version": version,
            }),
            &["dashboard", "plugin", "panel"],
        ),
        tool(
            "move_panel",
            "Moves a panel so its top-left is at column, row; the panels in its way move down. Answers the panels whose place changed.",
            json!({ "panel": panel, "column": { "type": "integer", "minimum": 1, "maximum": 4 }, "row": { "type": "integer", "minimum": 1 }, "version": version }),
            &["panel", "column", "row"],
        ),
        tool(
            "resize_panel",
            "Resizes a panel where it stands; the panels it now reaches move down. Answers the panels whose place changed.",
            json!({ "panel": panel, "width": { "type": "integer", "minimum": 1, "maximum": 4 }, "height": height, "version": version }),
            &["panel", "width", "height"],
        ),
        tool(
            "remove_panel",
            "Removes a panel; a Note's text or a Todos panel's list goes with it.",
            json!({ "panel": panel, "version": version }),
            &["panel"]
        ),
        tool(
            "write_note",
            "Replaces a Note panel's text (Markdown).",
            json!({ "panel": panel, "text": id("The whole text, in Markdown.") }),
            &["panel", "text"]
        ),
        tool(
            "add_todo",
            "Adds an item at the end of a Todos panel's list.",
            json!({ "panel": panel, "text": id("The item's text.") }),
            &["panel", "text"]
        ),
        tool(
            "check_todo",
            "Ticks an item of a Todos panel as done, or not done with done: false.",
            json!({ "panel": panel, "todo": id("The item's id (t_…), from get_dashboard."), "done": { "type": "boolean" } }),
            &["panel", "todo"],
        ),
        tool(
            "remove_todo",
            "Deletes an item of a Todos panel.",
            json!({ "panel": panel, "todo": id("The item's id (t_…).") }),
            &["panel", "todo"]
        ),
    ])
}

/// Whether the tool changes the file.
pub fn writes(name: &str) -> bool {
    matches!(
        name,
        "create_dashboard"
            | "rename_dashboard"
            | "delete_dashboard"
            | "add_panel"
            | "move_panel"
            | "resize_panel"
            | "remove_panel"
            | "write_note"
            | "add_todo"
            | "check_todo"
            | "remove_todo"
    )
}

/// Whether the tool only reads the file.
pub fn reads(name: &str) -> bool {
    matches!(name, "list_dashboards" | "get_dashboard")
}

/// The answer of a read tool.
pub fn read(name: &str, book: &Book, version: &str, args: Args) -> Result<Value, String> {
    match name {
        "list_dashboards" => {
            args.only(&[])?;
            let list: Vec<Value> = book
                .dashboards
                .iter()
                .map(|d| json!({ "id": d.id, "name": d.name, "icon": d.icon, "panelCount": d.panels.len() }))
                .collect();
            Ok(json!({ "version": version, "dashboards": list }))
        }
        "get_dashboard" => {
            args.only(&["dashboard"])?;
            let id = args.string("dashboard")?;
            let d = book
                .dashboard(id)
                .ok_or_else(|| format!("No dashboard {id}: list them with list_dashboards."))?;
            let mut v = model::dashboard_value(d);
            v["version"] = json!(version);
            Ok(v)
        }
        other => Err(format!("Unknown tool {other}.")),
    }
}

/// The version a layout tool was given, to check before it changes anything.
pub fn expected<'a>(name: &str, args: Args<'a>) -> Result<Option<&'a str>, String> {
    if matches!(
        name,
        "rename_dashboard" | "delete_dashboard" | "add_panel" | "move_panel" | "resize_panel" | "remove_panel"
    ) {
        args.opt_string("version")
    } else {
        Ok(None)
    }
}

/// A lent panel's defaults, as `slot.list` gives them: its title, width and height.
#[derive(Debug, PartialEq)]
pub struct Offered {
    pub title: String,
    pub width: u32,
    pub height: Height,
}

/// The built-in panels' defaults (wiki mockup: Note "Half · fits its content", Todos "Quarter · 3 rows").
pub fn own_offer(panel: &str) -> Option<Offered> {
    match panel {
        NOTE => Some(Offered {
            title: "Note".into(),
            width: 2,
            height: Height::Fit,
        }),
        TODOS => Some(Offered {
            title: "Todos".into(),
            width: 1,
            height: Height::Rows(3),
        }),
        NEEDS_YOU => Some(fitting("Needs you", 2)),
        WORKING => Some(fitting("Working now", 2)),
        SPEND => Some(fitting("Spend", 2)),
        BY_TAG => Some(fitting("By tag", 1)),
        _ => None,
    }
}

/// A conversation panel's defaults: fitting its content.
fn fitting(title: &str, width: u32) -> Offered {
    Offered {
        title: title.into(),
        width,
        height: Height::Fit,
    }
}

/// Applies a tool that changes the file; `offer` finds a contribution's defaults, or says why it is not offered.
pub fn write(name: &str, book: &mut Book, args: Args, limits: &Limits, offer: &dyn Fn(&str, &str) -> Result<Offered, String>) -> Result<Value, String> {
    match name {
        "create_dashboard" => {
            args.only(&["name", "icon"])?;
            let d = ops::create_dashboard(book, Some(args.string("name")?), args.opt_string("icon")?, limits)?;
            Ok(json!({ "id": d.id }))
        }
        "rename_dashboard" => {
            args.only(&["dashboard", "name", "icon", "version"])?;
            ops::rename_dashboard(book, args.string("dashboard")?, args.opt_string("name")?, args.opt_string("icon")?)
        }
        "delete_dashboard" => {
            args.only(&["dashboard", "version"])?;
            let (panels, items) = ops::delete_dashboard(book, args.string("dashboard")?)?;
            Ok(json!({ "deletedPanels": panels, "deletedTodoItems": items }))
        }
        "add_panel" => {
            args.only(&["dashboard", "plugin", "panel", "column", "row", "width", "height", "version"])?;
            let (plugin, panel) = (args.string("plugin")?, args.string("panel")?);
            let o = if plugin == OWN {
                own_offer(panel).ok_or_else(|| {
                    format!(
                        "{plugin}.{panel} is not a panel offered in this workspace: the Dashboard's {}",
                        model::OWN_KINDS
                    )
                })?
            } else {
                offer(plugin, panel)?
            };
            let at = match (opt_u32(args, "column", 1..=4)?, opt_u32(args, "row", 1..=model::MAX_ROW)?) {
                (Some(c), Some(r)) => Some((c, r)),
                (None, None) => None,
                _ => return Err("give column and row together, or neither.".into()),
            };
            let new = NewPanel {
                plugin: plugin.to_owned(),
                panel: panel.to_owned(),
                title: o.title,
                width: opt_u32(args, "width", 1..=4)?.unwrap_or(o.width),
                height: opt_height(args, "height")?.unwrap_or(o.height),
                at,
            };
            let p = ops::add_panel(book, args.string("dashboard")?, new, limits)?;
            Ok(json!({ "id": p.id, "column": p.column, "row": p.row, "width": p.width, "height": p.height.to_value() }))
        }
        "move_panel" => {
            args.only(&["panel", "column", "row", "version"])?;
            let moved = ops::move_panel(
                book,
                args.string("panel")?,
                int_u32(args, "column", 1..=4)?,
                int_u32(args, "row", 1..=model::MAX_ROW)?,
            )?;
            Ok(Value::Array(moved))
        }
        "resize_panel" => {
            args.only(&["panel", "width", "height", "version"])?;
            let height = opt_height(args, "height")?.ok_or("height is required")?;
            Ok(Value::Array(ops::resize_panel(
                book,
                args.string("panel")?,
                int_u32(args, "width", 1..=4)?,
                height,
            )?))
        }
        "remove_panel" => {
            args.only(&["panel", "version"])?;
            let id = args.string("panel")?;
            let items = ops::remove_panel(book, id)?;
            Ok(json!({ "removed": id, "deletedTodoItems": items }))
        }
        "write_note" => {
            args.only(&["panel", "text"])?;
            let id = args.string("panel")?;
            let bytes = ops::write_note(book, id, args.string("text")?, limits)?;
            Ok(json!({ "id": id, "bytes": bytes }))
        }
        "add_todo" => {
            args.only(&["panel", "text"])?;
            ops::todo_add(book, args.string("panel")?, args.string("text")?, limits)
        }
        "check_todo" => {
            args.only(&["panel", "todo", "done"])?;
            ops::todo_check(book, args.string("panel")?, args.string("todo")?, args.opt_bool("done")?.unwrap_or(true))
        }
        "remove_todo" => {
            args.only(&["panel", "todo"])?;
            let todo = args.string("todo")?;
            ops::todo_remove(book, args.string("panel")?, todo)?;
            Ok(json!({ "removed": todo }))
        }
        other => Err(format!("Unknown tool {other}.")),
    }
}
