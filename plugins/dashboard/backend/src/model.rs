//! The file's shape (wiki: Dashboard plugin › Storage): `{ version: 1, dashboards: [ { id, name,
//! icon, panels: [ { id, plugin, panel, title, width, height, column, row, config } ] } ] }`.
//!
//! The file may come from git or another editor, so it is read as untrusted: any key, type or
//! range that is not this shape makes the whole file unreadable ([`parse`]), and it is never
//! repaired. Written back pretty-printed with sorted keys ([`to_text`]).

pub mod automation;

use serde_json::{Map, Value, json};
use std::collections::HashSet;

/// The file format this backend reads and writes.
pub const FORMAT: u64 = 1;
/// The grid's columns.
pub const COLUMNS: u32 = 4;
/// The most rows a panel spans.
pub const MAX_ROWS: u32 = 8;
/// The latest row a panel may start on.
pub const MAX_ROW: u32 = 1000;
/// The plugin id of the built-in panels.
pub const OWN: &str = "dashboard";
/// The built-in panel kinds.
pub const NOTE: &str = "note";
pub const TODOS: &str = "todos";
/// The built-in conversation panels, drawn from the core's `conversation.list`
/// ([`crate::conversations`]): the file keeps only their settings (a Spend panel's `by`, a By tag
/// panel's `tag`), never what they show.
pub const NEEDS_YOU: &str = "needs-you";
pub const WORKING: &str = "working";
pub const SPEND: &str = "spend";
pub const BY_TAG: &str = "by-tag";

/// The Dashboard's own kinds, as a refusal names them.
pub const OWN_KINDS: &str = "its own are note, todos, needs-you, working, spend and by-tag.";

/// Whether `panel` is one of the Dashboard's own kinds.
pub fn is_own_kind(panel: &str) -> bool {
    [NOTE, TODOS, NEEDS_YOU, WORKING, SPEND, BY_TAG].contains(&panel)
}
/// The id of a workspace's first dashboard, before the file is written.
pub const FIRST_ID: &str = "d_first";

const MAX_NAME: usize = 80;
const MAX_TITLE: usize = 200;
const MAX_ICON: usize = 64;

/// A panel's height: its content's, or a number of rows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Height {
    Fit,
    Rows(u32),
}

impl Height {
    pub fn rows(self) -> u32 {
        match self {
            Height::Fit => 1,
            Height::Rows(n) => n,
        }
    }

    pub fn to_value(self) -> Value {
        match self {
            Height::Fit => json!("fit"),
            Height::Rows(n) => json!(n),
        }
    }

    /// `"fit"` or 1 to 8.
    pub fn parse(v: &Value) -> Result<Height, String> {
        match v {
            Value::String(s) if s == "fit" => Ok(Height::Fit),
            Value::Number(_) => match v.as_u64() {
                Some(n @ 1..=8) => Ok(Height::Rows(n as u32)),
                _ => Err(format!("a height is \"fit\" or 1 to {MAX_ROWS} rows, not {v}")),
            },
            _ => Err(format!("a height is \"fit\" or 1 to {MAX_ROWS} rows, not {v}")),
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Panel {
    pub id: String,
    pub plugin: String,
    pub panel: String,
    pub title: String,
    pub width: u32,
    pub height: Height,
    pub column: u32,
    pub row: u32,
    pub config: Map<String, Value>,
}

impl Panel {
    pub fn is(&self, plugin: &str, panel: &str) -> bool {
        self.plugin == plugin && self.panel == panel
    }

    /// The automation of an automated note: a Note whose config holds `automation`, checked when
    /// the panel was read ([`automation::check`]). Its `text`, if any, is then not shown.
    pub fn automation(&self) -> Option<&Map<String, Value>> {
        if !self.is(OWN, NOTE) {
            return None;
        }
        self.config.get(automation::KEY).and_then(Value::as_object)
    }

    /// The todo items of a Todos panel, as stored (unchecked shapes count as none).
    pub fn todo_count(&self) -> usize {
        if !self.is(OWN, TODOS) {
            return 0;
        }
        self.config.get("items").and_then(Value::as_array).map_or(0, Vec::len)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Dashboard {
    pub id: String,
    pub name: String,
    pub icon: String,
    pub panels: Vec<Panel>,
}

impl Dashboard {
    pub fn todo_count(&self) -> usize {
        self.panels.iter().map(Panel::todo_count).sum()
    }
}

/// The whole file.
#[derive(Debug, Clone, PartialEq)]
pub struct Book {
    pub dashboards: Vec<Dashboard>,
}

impl Book {
    /// What a workspace without the file shows: one empty dashboard, named "Dashboard".
    pub fn first() -> Book {
        Book {
            dashboards: vec![Dashboard {
                id: FIRST_ID.into(),
                name: "Dashboard".into(),
                icon: "layout-dashboard".into(),
                panels: Vec::new(),
            }],
        }
    }

    pub fn dashboard(&self, id: &str) -> Option<&Dashboard> {
        self.dashboards.iter().find(|d| d.id == id)
    }

    pub fn dashboard_mut(&mut self, id: &str) -> Result<&mut Dashboard, String> {
        self.dashboards
            .iter_mut()
            .find(|d| d.id == id)
            .ok_or_else(|| format!("No dashboard {id}: list them with list_dashboards."))
    }

    /// The dashboard holding panel `id`, and the panel's index in it.
    pub fn locate(&self, id: &str) -> Result<(usize, usize), String> {
        for (d, dash) in self.dashboards.iter().enumerate() {
            if let Some(p) = dash.panels.iter().position(|p| p.id == id) {
                return Ok((d, p));
            }
        }
        Err(format!("No panel {id}: read the dashboard again with get_dashboard."))
    }

    pub fn panel_mut(&mut self, id: &str) -> Result<&mut Panel, String> {
        let (d, p) = self.locate(id)?;
        Ok(&mut self.dashboards[d].panels[p])
    }
}

/// Whether `id` is `<prefix>_` and 1 to 64 letters or digits.
pub fn is_id(id: &str, prefix: char) -> bool {
    let mut chars = id.chars();
    chars.next() == Some(prefix) && chars.next() == Some('_') && (1..=64).contains(&chars.clone().count()) && chars.all(|c| c.is_ascii_alphanumeric())
}

/// A plugin id as the manifest reader allows it: lowercase letters, digits, `-`, `_`, 1 to 24.
pub fn is_plugin_id(id: &str) -> bool {
    (1..=24).contains(&id.len()) && id.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-' || c == '_') && !id.contains("__")
}

/// A contribution id: 1 to 64 characters, no spaces, no dot.
pub fn is_entry_id(id: &str) -> bool {
    (1..=64).contains(&id.len()) && id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
}

/// A name or a title: trimmed, not empty, at most `max` characters, no control character.
pub fn clean_text(what: &str, text: &str, max: usize) -> Result<String, String> {
    let t = text.trim();
    if t.is_empty() {
        return Err(format!("{what} is empty."));
    }
    if t.chars().count() > max {
        return Err(format!("{what} is longer than {max} characters."));
    }
    if t.chars().any(char::is_control) {
        return Err(format!("{what} holds a control character."));
    }
    Ok(t.to_owned())
}

pub fn clean_name(name: &str) -> Result<String, String> {
    clean_text("The name", name, MAX_NAME)
}

pub fn clean_title(title: &str) -> Result<String, String> {
    clean_text("The title", title, MAX_TITLE)
}

/// Another plugin's title made one we store: control characters become spaces, then trimmed and
/// cut to [`MAX_TITLE`] characters; `fallback` when nothing is left. Never refuses, since the
/// person did not write it.
pub fn fit_title(title: &str, fallback: &str) -> String {
    let fit = |s: &str| {
        let spaced: String = s.chars().map(|c| if c.is_control() { ' ' } else { c }).collect();
        let cut: String = spaced.trim().chars().take(MAX_TITLE).collect();
        cut.trim_end().to_owned()
    };
    let t = fit(title);
    if t.is_empty() { fit(fallback) } else { t }
}

pub fn clean_icon(icon: &str) -> Result<String, String> {
    let ok = (1..=MAX_ICON).contains(&icon.len()) && icon.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-');
    if ok {
        Ok(icon.to_owned())
    } else {
        Err(format!("{icon:?} is not an icon name (a Lucide name: lowercase letters, digits and -)."))
    }
}

fn only(what: &str, o: &Map<String, Value>, keys: &[&str]) -> Result<(), String> {
    match o.keys().find(|k| !keys.contains(&k.as_str())) {
        Some(k) => Err(format!("{what} has a key {k:?} this version does not know")),
        None => Ok(()),
    }
}

fn string<'a>(what: &str, o: &'a Map<String, Value>, key: &str) -> Result<&'a str, String> {
    o.get(key).and_then(Value::as_str).ok_or_else(|| format!("{what} has no string {key:?}"))
}

fn int(what: &str, o: &Map<String, Value>, key: &str, range: std::ops::RangeInclusive<u32>) -> Result<u32, String> {
    let n = o
        .get(key)
        .and_then(Value::as_u64)
        .ok_or_else(|| format!("{what} has no whole number {key:?}"))?;
    u32::try_from(n)
        .ok()
        .filter(|n| range.contains(n))
        .ok_or_else(|| format!("{what}: {key} {n} is outside {}..{}", range.start(), range.end()))
}

/// Reads one panel, from the file or from the view.
pub fn parse_panel(v: &Value) -> Result<Panel, String> {
    let o = v.as_object().ok_or("a panel is not an object")?;
    let id = string("a panel", o, "id")?;
    let what = format!("panel {id}");
    if !is_id(id, 'p') {
        return Err(format!("{what}: its id is not p_ followed by letters or digits"));
    }
    only(&what, o, &["id", "plugin", "panel", "title", "width", "height", "column", "row", "config"])?;
    let plugin = string(&what, o, "plugin")?;
    let panel = string(&what, o, "panel")?;
    if !is_plugin_id(plugin) || !is_entry_id(panel) {
        return Err(format!("{what}: {plugin}.{panel} is not a contribution's name"));
    }
    let width = int(&what, o, "width", 1..=COLUMNS)?;
    let height = Height::parse(o.get("height").unwrap_or(&Value::Null)).map_err(|e| format!("{what}: {e}"))?;
    let column = int(&what, o, "column", 1..=COLUMNS)?;
    let row = int(&what, o, "row", 1..=MAX_ROW)?;
    let config = match o.get("config") {
        None => Map::new(),
        Some(Value::Object(c)) => c.clone(),
        Some(_) => return Err(format!("{what}: config is not an object")),
    };
    if plugin == OWN
        && panel == NOTE
        && let Some(a) = config.get(automation::KEY)
    {
        automation::check(&what, a)?;
    }
    let title = clean_title(string(&what, o, "title")?).map_err(|e| format!("{what}: {e}"))?;
    Ok(Panel {
        id: id.into(),
        plugin: plugin.into(),
        panel: panel.into(),
        title,
        width,
        height,
        column,
        row,
        config,
    })
}

/// Reads one dashboard, from the file or from the view.
pub fn parse_dashboard(v: &Value) -> Result<Dashboard, String> {
    let o = v.as_object().ok_or("a dashboard is not an object")?;
    let id = string("a dashboard", o, "id")?;
    let what = format!("dashboard {id}");
    if !is_id(id, 'd') {
        return Err(format!("{what}: its id is not d_ followed by letters or digits"));
    }
    only(&what, o, &["id", "name", "icon", "panels"])?;
    let name = clean_name(string(&what, o, "name")?).map_err(|e| format!("{what}: {e}"))?;
    let icon = clean_icon(string(&what, o, "icon")?).map_err(|e| format!("{what}: {e}"))?;
    let panels = o
        .get("panels")
        .and_then(Value::as_array)
        .ok_or_else(|| format!("{what} has no list \"panels\""))?;
    let panels = panels.iter().map(parse_panel).collect::<Result<Vec<_>, _>>()?;
    let mut seen = HashSet::new();
    if let Some(p) = panels.iter().find(|p| !seen.insert(p.id.as_str())) {
        return Err(format!("{what}: the panel id {} is there twice", p.id));
    }
    Ok(Dashboard {
        id: id.into(),
        name,
        icon,
        panels,
    })
}

/// Why the file cannot be used.
#[derive(Debug, PartialEq)]
pub enum Unreadable {
    /// Not this shape: the reason, for the person.
    Invalid(String),
    /// Written by a newer version of the plugin.
    Newer(u64),
}

/// Reads the file's text.
pub fn parse(text: &str) -> Result<Book, Unreadable> {
    let v: Value = serde_json::from_str(text).map_err(|e| {
        let marker = text.lines().position(|l| l.starts_with("<<<<<<<") || l.starts_with(">>>>>>>"));
        Unreadable::Invalid(match marker {
            Some(line) => format!("it has git conflict markers (line {}) and is not valid JSON", line + 1),
            None => format!("it is not valid JSON ({e})"),
        })
    })?;
    let o = v.as_object().ok_or_else(|| Unreadable::Invalid("it is not a JSON object".into()))?;
    match o.get("version").and_then(Value::as_u64) {
        Some(FORMAT) => {}
        Some(n) if n > FORMAT => return Err(Unreadable::Newer(n)),
        _ => return Err(Unreadable::Invalid(format!("its \"version\" is not {FORMAT}"))),
    }
    only("the file", o, &["version", "dashboards"]).map_err(Unreadable::Invalid)?;
    let list = o
        .get("dashboards")
        .and_then(Value::as_array)
        .ok_or_else(|| Unreadable::Invalid("it has no list \"dashboards\"".into()))?;
    let dashboards = list.iter().map(parse_dashboard).collect::<Result<Vec<_>, _>>().map_err(Unreadable::Invalid)?;
    if dashboards.is_empty() {
        return Err(Unreadable::Invalid("it holds no dashboard".into()));
    }
    let mut ids = HashSet::new();
    for id in dashboards.iter().flat_map(|d| std::iter::once(&d.id).chain(d.panels.iter().map(|p| &p.id))) {
        if !ids.insert(id.as_str()) {
            return Err(Unreadable::Invalid(format!("the id {id} is there twice")));
        }
    }
    Ok(Book { dashboards })
}

pub fn panel_value(p: &Panel) -> Value {
    json!({
        "id": p.id, "plugin": p.plugin, "panel": p.panel, "title": p.title,
        "width": p.width, "height": p.height.to_value(), "column": p.column, "row": p.row,
        "config": Value::Object(p.config.clone()),
    })
}

pub fn dashboard_value(d: &Dashboard) -> Value {
    json!({ "id": d.id, "name": d.name, "icon": d.icon, "panels": d.panels.iter().map(panel_value).collect::<Vec<_>>() })
}

pub fn book_value(b: &Book) -> Value {
    json!({ "version": FORMAT, "dashboards": b.dashboards.iter().map(dashboard_value).collect::<Vec<_>>() })
}

/// The file's text: pretty-printed, keys sorted (serde_json's map is ordered), a final newline.
pub fn to_text(b: &Book) -> String {
    let mut s = serde_json::to_string_pretty(&book_value(b)).unwrap_or_default();
    s.push('\n');
    s
}

/// The size of a panel's config as written, in bytes.
pub fn config_bytes(config: &Map<String, Value>) -> usize {
    serde_json::to_string(config).map_or(0, |s| s.len())
}
