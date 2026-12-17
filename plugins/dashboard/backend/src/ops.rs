//! The changes to the file, each a pure function on a [`Book`], shared by the view's handlers and
//! the Assistant's tools (wiki: Dashboard plugin › Tools for the Assistant, › Todos). The caller
//! reads the file, applies one, and writes it ([`crate::plugin`]). An `Err` is one sentence for the
//! person or the model.

use crate::layout::{self, Cell};
use crate::model::{self, Book, Dashboard, Height, NOTE, OWN, Panel, TODOS};
use papote_plugin_sdk::ids::new_id;
use serde_json::{Map, Value, json};

/// The settings' `maximum`s in the manifest, held here too: the core's form checks them, but a
/// value from elsewhere must still never overflow on wasm32, where `usize` is 32 bits.
pub const MAX_DASHBOARDS: usize = 100;
pub const MAX_PANELS: usize = 100;
/// The file holds 1 MiB, so one panel can never use more.
pub const MAX_CONFIG_KB: usize = 1024;

/// The plugin's settings (manifest `settings`), with their defaults.
#[derive(Debug, Clone, PartialEq)]
pub struct Limits {
    pub max_dashboards: usize,
    pub max_panels: usize,
    pub max_config_kb: usize,
    /// The most one run of an automated note may write ([`crate::outputs`]).
    pub max_output_kb: usize,
}

impl Default for Limits {
    fn default() -> Limits {
        Limits {
            max_dashboards: 9,
            max_panels: 12,
            max_config_kb: 16,
            max_output_kb: 32,
        }
    }
}

impl Limits {
    /// Takes Papote's resolved settings; a missing or odd value keeps the current one, and one
    /// past its maximum is held to it.
    pub fn apply(&mut self, settings: &Value) {
        let get = |k: &str, max: usize| {
            settings
                .get(k)
                .and_then(Value::as_u64)
                .filter(|n| *n >= 1)
                .map(|n| usize::try_from(n).unwrap_or(usize::MAX).min(max))
        };
        if let Some(n) = get("maxDashboards", MAX_DASHBOARDS) {
            self.max_dashboards = n;
        }
        if let Some(n) = get("maxPanels", MAX_PANELS) {
            self.max_panels = n;
        }
        if let Some(n) = get("maxConfigKB", MAX_CONFIG_KB) {
            self.max_config_kb = n;
        }
        if let Some(n) = get("maxOutputKB", crate::outputs::MAX_OUTPUT_KB) {
            self.max_output_kb = n;
        }
    }

    pub fn max_config_bytes(&self) -> usize {
        self.max_config_kb.saturating_mul(1024)
    }

    pub fn to_value(&self) -> Value {
        json!({ "maxDashboards": self.max_dashboards, "maxPanels": self.max_panels, "maxConfigKB": self.max_config_kb, "maxOutputKB": self.max_output_kb })
    }
}

/// Refuses a config over the limit, naming it.
pub fn check_config(config: &Map<String, Value>, limits: &Limits) -> Result<(), String> {
    let bytes = model::config_bytes(config);
    if bytes > limits.max_config_bytes() {
        return Err(format!(
            "Too large: this panel's settings would be {:.1} KB, and a panel keeps {} KB at most (setting “Largest saved setting of one panel”).",
            bytes as f64 / 1024.0,
            limits.max_config_kb
        ));
    }
    Ok(())
}

/// Checks a config that replaces `before` only when it grew: one already over a limit the person
/// lowered (or that came with the file) can still shrink back under it.
fn check_growth(before: &Map<String, Value>, after: &Map<String, Value>, limits: &Limits) -> Result<(), String> {
    if model::config_bytes(after) > model::config_bytes(before) {
        check_config(after, limits)?;
    }
    Ok(())
}

pub fn cells_of(d: &Dashboard) -> Vec<Cell> {
    d.panels
        .iter()
        .map(|p| Cell {
            id: p.id.clone(),
            width: p.width,
            height: p.height,
            column: p.column,
            row: p.row,
        })
        .collect()
}

/// Puts the placed `cells` back on the dashboard's panels, in reading order; answers the panels
/// whose place or width changed, `[ { id, column, row, width } ]`.
fn apply_cells(d: &mut Dashboard, cells: Vec<Cell>) -> Vec<Value> {
    let mut changed = Vec::new();
    let mut panels = Vec::with_capacity(cells.len());
    for c in cells {
        let Some(i) = d.panels.iter().position(|p| p.id == c.id) else { continue };
        let mut p = d.panels.swap_remove(i);
        if (p.column, p.row, p.width, p.height) != (c.column, c.row, c.width, c.height) {
            changed.push(json!({ "id": p.id, "column": c.column, "row": c.row, "width": c.width, "height": c.height.to_value() }));
        }
        (p.column, p.row, p.width, p.height) = (c.column, c.row, c.width, c.height);
        panels.push(p);
    }
    d.panels = panels;
    changed
}

/// "Dashboard 2", "Dashboard 3"…: the next number no other dashboard has taken.
pub fn next_name(book: &Book) -> String {
    let mut n = book.dashboards.len() + 1;
    while book.dashboards.iter().any(|d| d.name == format!("Dashboard {n}")) {
        n += 1;
    }
    format!("Dashboard {n}")
}

pub fn create_dashboard(book: &mut Book, name: Option<&str>, icon: Option<&str>, limits: &Limits) -> Result<Dashboard, String> {
    if book.dashboards.len() >= limits.max_dashboards {
        return Err(format!(
            "This workspace has {} dashboards, the most it may hold (setting “Most dashboards in a workspace”).",
            book.dashboards.len()
        ));
    }
    let name = match name {
        Some(n) => model::clean_name(n)?,
        None => next_name(book),
    };
    let icon = model::clean_icon(icon.unwrap_or("layout-dashboard"))?;
    let d = Dashboard {
        id: new_id("d"),
        name,
        icon,
        panels: Vec::new(),
    };
    book.dashboards.push(d.clone());
    Ok(d)
}

pub fn rename_dashboard(book: &mut Book, id: &str, name: Option<&str>, icon: Option<&str>) -> Result<Value, String> {
    let name = name.map(model::clean_name).transpose()?;
    let icon = icon.map(model::clean_icon).transpose()?;
    let d = book.dashboard_mut(id)?;
    if let Some(n) = name {
        d.name = n;
    }
    if let Some(i) = icon {
        d.icon = i;
    }
    Ok(json!({ "id": d.id, "name": d.name, "icon": d.icon }))
}

/// Deletes a dashboard with its panels; answers how many panels and todo items went with it.
pub fn delete_dashboard(book: &mut Book, id: &str) -> Result<(usize, usize), String> {
    let i = book.dashboards.iter().position(|d| d.id == id).ok_or_else(|| format!("No dashboard {id}."))?;
    if book.dashboards.len() == 1 {
        return Err("This is the workspace's only dashboard: it cannot be deleted.".into());
    }
    let d = book.dashboards.remove(i);
    Ok((d.panels.len(), d.todo_count()))
}

/// Puts the dashboards in the order of `ids`, which must name each once.
pub fn order_dashboards(book: &mut Book, ids: &[String]) -> Result<(), String> {
    let mut sorted: Vec<&str> = ids.iter().map(String::as_str).collect();
    sorted.sort_unstable();
    let mut have: Vec<&str> = book.dashboards.iter().map(|d| d.id.as_str()).collect();
    have.sort_unstable();
    if sorted != have {
        return Err("The order must name every dashboard once: read them again.".into());
    }
    book.dashboards.sort_by_key(|d| ids.iter().position(|i| *i == d.id));
    Ok(())
}

fn check_kind(p: &Panel) -> Result<(), String> {
    if p.plugin == OWN && p.panel != NOTE && p.panel != TODOS {
        return Err(format!("The Dashboard has no panel {:?}: its own are note and todos.", p.panel));
    }
    Ok(())
}

/// The view's whole dashboard, replacing the one of that id or added after the others.
pub fn save_dashboard(book: &mut Book, d: Dashboard, limits: &Limits) -> Result<(), String> {
    let old = book.dashboards.iter().position(|o| o.id == d.id);
    for p in &d.panels {
        check_kind(p)?;
        if book.dashboards.iter().any(|o| o.id != d.id && o.panels.iter().any(|q| q.id == p.id)) {
            return Err(format!("The panel id {} is taken by another dashboard.", p.id));
        }
        match old.and_then(|i| book.dashboards[i].panels.iter().find(|q| q.id == p.id)) {
            Some(q) => check_growth(&q.config, &p.config, limits)?,
            None => check_config(&p.config, limits)?,
        }
    }
    let had = old.map_or(0, |i| book.dashboards[i].panels.len());
    if d.panels.len() > limits.max_panels && d.panels.len() > had {
        return Err(format!(
            "A dashboard holds {} panels at most (setting “Most panels on a dashboard”).",
            limits.max_panels
        ));
    }
    match old {
        Some(i) => book.dashboards[i] = d,
        None if book.dashboards.len() >= limits.max_dashboards => {
            return Err(format!(
                "This workspace holds {} dashboards at most (setting “Most dashboards in a workspace”).",
                limits.max_dashboards
            ));
        }
        None => book.dashboards.push(d),
    }
    Ok(())
}

/// A panel to add: its contribution, title, size, and where (`None`: the first empty slot it fits).
pub struct NewPanel {
    pub plugin: String,
    pub panel: String,
    pub title: String,
    pub width: u32,
    pub height: Height,
    pub at: Option<(u32, u32)>,
}

pub fn add_panel(book: &mut Book, dashboard: &str, new: NewPanel, limits: &Limits) -> Result<Panel, String> {
    let title = model::clean_title(&new.title)?;
    let d = book.dashboard_mut(dashboard)?;
    if d.panels.len() >= limits.max_panels {
        return Err(format!(
            "This dashboard has {} panels, the most it may hold (setting “Most panels on a dashboard”).",
            d.panels.len()
        ));
    }
    if !(1..=model::COLUMNS).contains(&new.width) {
        return Err(format!("width is 1 to {} columns.", model::COLUMNS));
    }
    let cells = cells_of(d);
    let (column, row) = new.at.unwrap_or_else(|| {
        let s = layout::first_slot_for(&cells, new.width);
        (s.column, s.row)
    });
    if !(1..=model::COLUMNS).contains(&column) || !(1..=model::MAX_ROW).contains(&row) {
        return Err(format!("column is 1 to {}, row 1 to {}.", model::COLUMNS, model::MAX_ROW));
    }
    let config = if new.plugin == OWN && new.panel == TODOS {
        json!({ "items": [] })
    } else {
        json!({})
    };
    let p = Panel {
        id: new_id("p"),
        plugin: new.plugin,
        panel: new.panel,
        title,
        width: new.width,
        height: new.height,
        column,
        row,
        config: config.as_object().cloned().unwrap_or_default(),
    };
    check_kind(&p)?;
    let cell = Cell {
        id: p.id.clone(),
        width: p.width,
        height: p.height,
        column,
        row,
    };
    let placed = layout::place(&cells, &cell, row, column, None)?;
    d.panels.push(p.clone());
    apply_cells(d, placed);
    Ok(d.panels.iter().find(|q| q.id == p.id).cloned().unwrap_or(p))
}

/// Moves panel `id` to dashboard `to` in one write, with its id and config (a Note's text, a Todos
/// list, a lent panel's settings), on the first empty slot it fits there; the dashboard it leaves
/// keeps its other panels where they stand. Answers the panel as placed.
pub fn transfer_panel(book: &mut Book, id: &str, to: &str, limits: &Limits) -> Result<Panel, String> {
    let (di, pi) = book.locate(id)?;
    let ti = book
        .dashboards
        .iter()
        .position(|d| d.id == to)
        .ok_or_else(|| format!("No dashboard {to}: list them with list_dashboards."))?;
    if ti == di {
        return Err("The panel is on that dashboard already.".into());
    }
    let target = &book.dashboards[ti];
    if target.panels.len() >= limits.max_panels {
        return Err(format!(
            "{} has {} panels, the most it may hold (setting “Most panels on a dashboard”).",
            target.name,
            target.panels.len()
        ));
    }
    let mut p = book.dashboards[di].panels[pi].clone();
    let cells = cells_of(target);
    let slot = layout::first_slot_for(&cells, p.width);
    let cell = Cell {
        id: p.id.clone(),
        width: p.width,
        height: p.height,
        column: slot.column,
        row: slot.row,
    };
    let placed = layout::place(&cells, &cell, slot.row, slot.column, None)?;
    book.dashboards[di].panels.remove(pi);
    (p.column, p.row) = (slot.column, slot.row);
    let t = &mut book.dashboards[ti];
    t.panels.push(p.clone());
    apply_cells(t, placed);
    Ok(t.panels.iter().find(|q| q.id == p.id).cloned().unwrap_or(p))
}

/// Moves panel `id` to (`column`, `row`); the panels in its way go down. Answers who moved.
pub fn move_panel(book: &mut Book, id: &str, column: u32, row: u32) -> Result<Vec<Value>, String> {
    if !(1..=model::COLUMNS).contains(&column) || !(1..=model::MAX_ROW).contains(&row) {
        return Err(format!("column is 1 to {}, row 1 to {}.", model::COLUMNS, model::MAX_ROW));
    }
    let (di, pi) = book.locate(id)?;
    let d = &mut book.dashboards[di];
    let cells = cells_of(d);
    let cell = cells[pi].clone();
    Ok(apply_cells(d, layout::place(&cells, &cell, row, column, None)?))
}

/// Resizes panel `id` where it stands; the panels it now reaches go down. Answers who moved.
pub fn resize_panel(book: &mut Book, id: &str, width: u32, height: Height) -> Result<Vec<Value>, String> {
    if !(1..=model::COLUMNS).contains(&width) {
        return Err(format!("width is 1 to {} columns.", model::COLUMNS));
    }
    let (di, _) = book.locate(id)?;
    let d = &mut book.dashboards[di];
    let cells = cells_of(d);
    Ok(apply_cells(d, layout::resize(&cells, id, Some(width), Some(height))?))
}

/// Removes panel `id`; answers how many todo items went with it.
pub fn remove_panel(book: &mut Book, id: &str) -> Result<usize, String> {
    let (di, pi) = book.locate(id)?;
    Ok(book.dashboards[di].panels.remove(pi).todo_count())
}

fn own_panel<'a>(book: &'a mut Book, id: &str, kind: &str) -> Result<&'a mut Panel, String> {
    let p = book.panel_mut(id)?;
    if !p.is(OWN, kind) {
        return Err(format!("Panel {id} is not a {} panel.", if kind == NOTE { "Note" } else { "Todos" }));
    }
    Ok(p)
}

/// Sets a Note's text; answers its size in bytes.
pub fn write_note(book: &mut Book, id: &str, text: &str, limits: &Limits) -> Result<usize, String> {
    let p = own_panel(book, id, NOTE)?;
    if p.automation().is_some() {
        return Err(format!(
            "Panel {id} is an automated note: its runs write its text, and a text written here would never be shown."
        ));
    }
    let mut config = p.config.clone();
    config.insert("text".into(), json!(text));
    check_growth(&p.config, &config, limits)?;
    p.config = config;
    Ok(text.len())
}

/// A Todos panel's items, checked: `{ id, text, done }` each.
fn items(p: &Panel) -> Result<Vec<Value>, String> {
    let bad = || format!("The list of {} cannot be read: its items are not {{ id, text, done }}.", p.title);
    let list = match p.config.get("items") {
        None => return Ok(Vec::new()),
        Some(v) => v.as_array().ok_or_else(bad)?,
    };
    for item in list {
        let ok = item["id"].as_str().is_some_and(|i| model::is_id(i, 't')) && item["text"].is_string() && item["done"].is_boolean();
        if !ok {
            return Err(bad());
        }
    }
    Ok(list.clone())
}

/// Puts the list back. Only [`todo_add`] checks the limit: a tick, a remove or a clear adds no
/// text (a tick undone is one byte), so a list over a lowered limit can still be brought under it.
fn set_items(p: &mut Panel, list: Vec<Value>) {
    p.config.insert("items".into(), Value::Array(list));
}

pub fn todo_add(book: &mut Book, id: &str, text: &str, limits: &Limits) -> Result<Value, String> {
    let text = model::clean_text("The todo", text, 1000)?;
    let p = own_panel(book, id, TODOS)?;
    let mut list = items(p)?;
    let item = json!({ "id": new_id("t"), "text": text, "done": false });
    list.push(item.clone());
    let mut config = p.config.clone();
    config.insert("items".into(), Value::Array(list));
    check_config(&config, limits).map_err(|e| format!("Not added: {e}"))?;
    p.config = config;
    Ok(item)
}

pub fn todo_check(book: &mut Book, id: &str, todo: &str, done: bool) -> Result<Value, String> {
    let p = own_panel(book, id, TODOS)?;
    let mut list = items(p)?;
    let item = list
        .iter_mut()
        .find(|i| i["id"] == todo)
        .ok_or_else(|| format!("No todo {todo} in {}.", p.title))?;
    item["done"] = json!(done);
    set_items(p, list);
    Ok(json!({ "id": todo, "done": done }))
}

pub fn todo_remove(book: &mut Book, id: &str, todo: &str) -> Result<(), String> {
    let p = own_panel(book, id, TODOS)?;
    let mut list = items(p)?;
    let before = list.len();
    list.retain(|i| i["id"] != todo);
    if list.len() == before {
        return Err(format!("No todo {todo} in {}.", p.title));
    }
    set_items(p, list);
    Ok(())
}

/// Removes the done items; answers how many.
pub fn todo_clear_done(book: &mut Book, id: &str) -> Result<usize, String> {
    let p = own_panel(book, id, TODOS)?;
    let mut list = items(p)?;
    let before = list.len();
    list.retain(|i| i["done"] != true);
    let gone = before - list.len();
    set_items(p, list);
    Ok(gone)
}

#[cfg(test)]
mod tests;
