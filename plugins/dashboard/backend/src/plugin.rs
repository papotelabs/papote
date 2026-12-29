//! The protocol part that is the Dashboard's own, on `papote-plugin-sdk` (the SDK answers MCP's
//! handshake, `tools/list`, errors and settings): the tab's handlers, the `shell.search`
//! handler, the 13 tools and the notifications `slot.changed` and the settings'. The automated
//! notes' handlers and the core's `automation.*` messages are in [`crate::automate`].
//!
//! Every change goes through [`Dashboard::change`]: read the file, check the version the caller
//! read (when it gave one), apply, write, then tell every running view `changed { version }`
//! through the [`Outbox`], which the component sends after each answer.

use crate::automate::{Automations, RESYNC, RETRY, Synced};
use crate::conversations::{self, Conversations, NoConversations};
use crate::model::{self, Book, automation};
use crate::ops::{self, Limits};
use crate::outputs::{self, Outputs};
use crate::slot_list::SlotList;
use crate::store::{self, Loaded, Store};
use crate::{switch, tools};
use papote_plugin_sdk::{Args, Outbox, Plugin, RpcError, ToolCall, ToolResult};
use serde_json::{Value, json};

/// The slot this plugin offers.
pub const SLOT: &str = "dashboard.panel";

/// The core's `slot.list` (`papote:plugin/slots`.`contributions` in the component).
pub trait Slots {
    fn list(&mut self, slot: &str) -> Result<Value, String>;
}

/// No core: lists nothing (a native test that gives none).
pub struct NoCore;

impl Slots for NoCore {
    fn list(&mut self, _slot: &str) -> Result<Value, String> {
        Ok(json!({ "contributions": [], "unavailable": [], "errors": [], "plugins": [{ "id": model::OWN, "name": "Dashboard" }], "withheld": [] }))
    }
}

/// Why a change was not made.
#[derive(Debug, PartialEq)]
pub enum Refused {
    /// The file changed since the caller read it: its version now.
    Conflict(String),
    /// One sentence for the person or the model.
    Failed(String),
}

pub struct Dashboard {
    pub store: Store,
    /// The automated notes' outputs, in `local/` beside the file.
    pub outputs: Outputs,
    pub limits: Limits,
    pub slots: Box<dyn Slots>,
    /// The core's `automation.*` requests; without one ([`NoCore`]) nothing is listed.
    pub automations: Box<dyn Automations>,
    /// The core's `conversation.*` requests, for the conversation panels.
    pub conversations: Box<dyn Conversations>,
    pub(crate) synced: Synced,
}

impl Dashboard {
    pub fn new(store: Store, slots: Box<dyn Slots>) -> Dashboard {
        Dashboard {
            outputs: Outputs::new(store.dir().join(outputs::DIR)),
            store,
            limits: Limits::default(),
            slots,
            automations: Box::new(NoCore),
            conversations: Box::new(NoConversations),
            synced: Synced::default(),
        }
    }

    /// With the core's automations (`papote:plugin/automation` in the component).
    pub fn with_automations(mut self, automations: Box<dyn Automations>) -> Dashboard {
        self.automations = automations;
        self
    }

    /// With the core's conversations (`papote:plugin/conversation` in the component).
    pub fn with_conversations(mut self, conversations: Box<dyn Conversations>) -> Dashboard {
        self.conversations = conversations;
        self
    }

    /// Reads the file, applies `f`, writes it and tells the views. `expect`: the version the caller
    /// read, refused when the file is no longer that. A Note switched to automated or back, and a
    /// panel removed, change the output files with it ([`switch::plan`]); the automations are
    /// then listed again for the core.
    pub fn change<T>(
        &mut self,
        out: &mut Outbox,
        expect: Option<&str>,
        f: impl FnOnce(&mut Book, &Limits) -> Result<T, String>,
    ) -> Result<(T, String), Refused> {
        let loaded = self.store.load().map_err(Refused::Failed)?;
        if let Some(v) = expect
            && v != loaded.version()
        {
            return Err(Refused::Conflict(loaded.version().to_owned()));
        }
        let mut book = match loaded {
            Loaded::Missing => Book::first(),
            Loaded::Read { book, .. } => book,
            Loaded::Unreadable { reason, .. } => {
                return Err(Refused::Failed(format!(
                    "Could not read this workspace's dashboards: .papote/dashboard/dashboards.json: {reason}. Nothing is saved over it."
                )));
            }
        };
        let before = book.clone();
        let result = f(&mut book, &self.limits).map_err(Refused::Failed)?;
        let effects = switch::plan(&before, &mut book, &self.outputs, &self.limits).map_err(Refused::Failed)?;
        // Never write what the reader would refuse (its size cap, then its parser): that would
        // make every dashboard read-only.
        let text = model::to_text(&book);
        if store::too_large(text.len()) {
            return Err(Refused::Failed(
                "This change would make the dashboards file larger than 1 MiB, the most it can read back: nothing is saved. Remove panels, notes or todos first.".into(),
            ));
        }
        if let Err(why) = model::parse(&text) {
            return Err(Refused::Failed(format!(
                "This change would make the dashboards file unreadable ({why:?}): nothing is saved."
            )));
        }
        // A note's text moved to its output is written there first: a text that could not be
        // kept is not taken out of the shared file.
        for (panel, moved) in &effects.write {
            self.outputs
                .write(panel, moved, None, &outputs::now(), self.limits.max_output_kb)
                .map_err(Refused::Failed)?;
        }
        let version = self.store.save(&text).map_err(Refused::Failed)?;
        let mut removed = Vec::new();
        for panel in &effects.remove {
            match self.outputs.remove(panel) {
                Ok(true) => removed.push(panel),
                Ok(false) => {}
                Err(why) => eprintln!("dashboard: {why}"),
            }
        }
        out.event("changed", json!({ "version": version }));
        // Each output written or deleted: a view showing it reads it again.
        for panel in effects.write.iter().map(|(panel, _)| panel).chain(removed) {
            out.event("output", json!({ "panel": panel }));
        }
        self.sync(&book, &version, out);
        Ok((result, version))
    }

    /// A write's result with the file's new version: `{ …result, version }` for an object,
    /// `{ result, version }` for anything else. Handlers and tools both answer this way.
    fn with_version(result: Value, version: String) -> Value {
        match result {
            Value::Object(mut o) => {
                o.insert("version".into(), json!(version));
                Value::Object(o)
            }
            other => json!({ "result": other, "version": version }),
        }
    }

    /// The answer of a handler that changed the file: `{ version, …out }`, or `{ conflict }`.
    fn answer(r: Result<(Value, String), Refused>) -> Result<Value, String> {
        match r {
            Ok((result, version)) => Ok(Self::with_version(result, version)),
            Err(Refused::Conflict(version)) => Ok(json!({ "conflict": { "version": version } })),
            Err(Refused::Failed(why)) => Err(why),
        }
    }

    /// Runs a handler; `None` for a name that is none.
    fn call_handler(&mut self, method: &str, params: &Value, out: &mut Outbox) -> Option<Result<Value, String>> {
        let args = Args::new(params);
        let r = match method {
            "dashboards.read" => args.only(&[]).and_then(|()| self.read(out)),
            "outputs.read" => self.outputs_read(args),
            "automation.state" => self.automation_state(args, out),
            "automation.stop" => self.automation_stop(args),
            "automation.finished" => self.finished(args, out),
            "automation.current" => self.current(args, out),
            "contributions.list" => args.only(&[]).and_then(|()| self.slots.list(SLOT)),
            conversations::HANDLER => conversations::list(self.conversations.as_mut(), params),
            "dashboard.save" => (|| {
                args.only(&["version", "dashboard"])?;
                let expect = args.string("version")?;
                let d = model::parse_dashboard(args.get("dashboard").ok_or("dashboard is required")?)?;
                // The hash of each automation saved, for the view to approve what it saved.
                let id = d.id.clone();
                Self::answer(self.change(out, Some(expect), |b, l| {
                    ops::save_dashboard(b, d, l)?;
                    Ok(json!({ "hashes": automation::hashes(b.dashboards.iter().filter(|x| x.id == id).flat_map(|x| &x.panels)) }))
                }))
            })(),
            "dashboard.create" => (|| {
                args.only(&["version", "name", "icon"])?;
                let expect = args.string("version")?;
                let (name, icon) = (args.opt_string("name")?, args.opt_string("icon")?);
                Self::answer(self.change(out, Some(expect), |b, l| {
                    ops::create_dashboard(b, name, icon, l).map(|d| json!({ "id": d.id, "name": d.name }))
                }))
            })(),
            "dashboard.delete" => (|| {
                args.only(&["version", "id"])?;
                let (expect, id) = (args.string("version")?, args.string("id")?);
                Self::answer(self.change(out, Some(expect), |b, _| {
                    ops::delete_dashboard(b, id).map(|(p, t)| json!({ "deletedPanels": p, "deletedTodoItems": t }))
                }))
            })(),
            "dashboards.order" => (|| {
                args.only(&["version", "ids"])?;
                let expect = args.string("version")?;
                let ids: Vec<String> = args
                    .get("ids")
                    .and_then(Value::as_array)
                    .ok_or("ids is a list")?
                    .iter()
                    .map(|v| v.as_str().map(str::to_owned).ok_or("ids is a list of dashboard ids"))
                    .collect::<Result<_, _>>()?;
                Self::answer(self.change(out, Some(expect), |b, _| ops::order_dashboards(b, &ids).map(|()| json!({}))))
            })(),
            "panel.transfer" => (|| {
                args.only(&["version", "panel", "to"])?;
                let (expect, panel, to) = (args.string("version")?, args.string("panel")?, args.string("to")?);
                Self::answer(self.change(out, Some(expect), |b, l| {
                    ops::transfer_panel(b, panel, to, l).map(|p| json!({ "id": p.id, "dashboard": to, "column": p.column, "row": p.row }))
                }))
            })(),
            "todo.add" | "todo.set" | "todo.remove" | "todo.clear-done" => self.todo(method, args, out),
            "search" => self.search(args),
            _ => return None,
        };
        Some(r)
    }

    /// `dashboards.read`: the file as the view needs it, with `hashes`, the approval hash of each
    /// automated note as shown. The view reads again when its tab is shown, so this is where a
    /// pull or a hand edit is noticed, and where a list the core did not take whole is sent again.
    fn read(&mut self, out: &mut Outbox) -> Result<Value, String> {
        let limits = self.limits.to_value();
        let loaded = self.store.load()?;
        self.refresh(&loaded, out);
        Ok(match loaded {
            Loaded::Missing => {
                json!({ "state": "missing", "version": "", "dashboards": model::book_value(&Book::first())["dashboards"], "hashes": {}, "limits": limits })
            }
            Loaded::Read { book, version } => {
                let hashes = automation::hashes(book.dashboards.iter().flat_map(|d| &d.panels));
                json!({ "state": "ok", "version": version, "dashboards": model::book_value(&book)["dashboards"], "hashes": hashes, "limits": limits })
            }
            Loaded::Unreadable { reason, version } => {
                json!({ "state": "unreadable", "version": version, "reason": reason, "dashboards": [], "limits": limits })
            }
        })
    }

    /// The todo operations: applied to the file as it is now, no version (wiki: › Todos).
    fn todo(&mut self, method: &str, args: Args, out: &mut Outbox) -> Result<Value, String> {
        let instance = args.string("instance")?;
        let r = match method {
            "todo.add" => {
                args.only(&["instance", "text"])?;
                let text = args.string("text")?;
                self.change(out, None, |b, l| ops::todo_add(b, instance, text, l).map(|item| json!({ "item": item })))
            }
            "todo.set" => {
                args.only(&["instance", "todo", "done"])?;
                let (todo, done) = (args.string("todo")?, args.opt_bool("done")?.ok_or("done is required")?);
                self.change(out, None, |b, _| ops::todo_check(b, instance, todo, done))
            }
            "todo.remove" => {
                args.only(&["instance", "todo"])?;
                let todo = args.string("todo")?;
                self.change(out, None, |b, _| ops::todo_remove(b, instance, todo).map(|()| json!({})))
            }
            _ => {
                args.only(&["instance"])?;
                self.change(out, None, |b, _| ops::todo_clear_done(b, instance).map(|n| json!({ "cleared": n })))
            }
        };
        Self::answer(r)
    }

    /// `search`, the `shell.search` provider: the dashboards whose name holds the query. At most
    /// `limit` of them (1 to 100, 8 when not given), those whose name starts with the query first;
    /// `more` counts the matching dashboards left out, so `results` and `more` add up to every
    /// dashboard that matches. A result's `detail` says how many panels the dashboard holds.
    fn search(&mut self, args: Args) -> Result<Value, String> {
        args.only(&["workspace", "query", "seq", "limit", "context", "locale"])?;
        let ws = args.string("workspace")?;
        let query = args.string("query")?.trim().to_lowercase();
        let seq = args.get("seq").cloned().unwrap_or(Value::Null);
        let w = crate::words::words(args.opt_string("locale")?);
        let limit = args.opt_int("limit", 1..=100)?.unwrap_or(8) as usize;
        if query.is_empty() {
            return Ok(json!({ "seq": seq, "results": [] }));
        }
        let book = match self.store.load() {
            Ok(Loaded::Read { book, .. }) => book,
            Ok(Loaded::Missing) => Book::first(),
            _ => return Ok(json!({ "seq": seq, "results": [] })),
        };
        // The score ranks the Dashboard's own results; it is not a measure other providers share.
        let mut found: Vec<_> = book
            .dashboards
            .iter()
            .filter_map(|d| {
                let name = d.name.to_lowercase();
                name.contains(&query).then(|| (if name.starts_with(&query) { 0.9_f64 } else { 0.6 }, d))
            })
            .collect();
        // Stable: dashboards of one score stay in their own order. The best are the ones kept.
        found.sort_by(|a, b| b.0.total_cmp(&a.0));
        let results: Vec<Value> = found
            .iter()
            .take(limit)
            .map(|(score, d)| {
                let route = format!("/w/{ws}/dashboard/{}", d.id);
                json!({ "id": d.id, "group": w.dashboards_group, "title": d.name, "detail": w.panels(d.panels.len()), "icon": d.icon, "action": { "route": route }, "score": score })
            })
            .collect();
        Ok(json!({ "seq": seq, "results": results, "more": found.len() - results.len() }))
    }

    /// One tool: a failure is a result with `isError` (the SDK's), whatever the text.
    fn run_tool(&mut self, name: &str, args: Args, out: &mut Outbox) -> Result<Value, String> {
        if tools::writes(name) {
            self.write_tool(name, args, out)
        } else if tools::reads(name) {
            self.read_tool(name, args, out)
        } else {
            Err(format!("Unknown tool {name}."))
        }
    }

    fn read_tool(&mut self, name: &str, args: Args, out: &mut Outbox) -> Result<Value, String> {
        let loaded = self.store.load()?;
        self.notice(&loaded, out);
        match loaded {
            Loaded::Missing => tools::read(name, &Book::first(), "", args),
            Loaded::Read { book, version } => tools::read(name, &book, &version, args),
            Loaded::Unreadable { reason, .. } => Err(format!(
                "This workspace's dashboards cannot be read: .papote/dashboard/dashboards.json: {reason}."
            )),
        }
    }

    fn write_tool(&mut self, name: &str, args: Args, out: &mut Outbox) -> Result<Value, String> {
        let expect = tools::expected(name, args)?;
        // A lent panel is checked against `slot.list` before the file is read.
        let lent = name == "add_panel" && args.opt_string("plugin")?.is_some_and(|p| p != model::OWN);
        let listed = if lent { Some(SlotList::parse(&self.slots.list(SLOT)?)) } else { None };
        let lookup = |plugin: &str, panel: &str| {
            listed
                .as_ref()
                .ok_or_else(|| "slot.list was not asked".to_owned())
                .and_then(|l| l.offer(plugin, panel))
        };
        match self.change(out, expect, |b, l| tools::write(name, b, args, l, &lookup)) {
            Ok((result, version)) => Ok(Self::with_version(result, version)),
            Err(Refused::Conflict(now)) => Err(format!(
                "The dashboards changed since you read them (version now {now}): read again with get_dashboard and retry."
            )),
            Err(Refused::Failed(why)) => Err(why),
        }
    }
}

impl Plugin for Dashboard {
    const NAME: &'static str = "dashboard";
    const VERSION: &'static str = env!("CARGO_PKG_VERSION");
    const SETTINGS: bool = true;

    fn tools(&self) -> Value {
        tools::tools()
    }

    fn call_tool(&mut self, call: ToolCall<'_>, out: &mut Outbox) -> Result<ToolResult, String> {
        self.start(out);
        self.run_tool(call.name, Args::new(call.arguments), out).map(|v| ToolResult::json(&v))
    }

    fn handle(&mut self, method: &str, params: &Value, out: &mut Outbox) -> Result<Value, RpcError> {
        self.start(out);
        Ok(self.call_handler(method, params, out).ok_or_else(|| RpcError::no_method(method))??)
    }

    fn notification(&mut self, method: &str, params: &Value, out: &mut Outbox) {
        self.start(out);
        if method == "slot.changed" && params["slot"] == SLOT {
            out.event("contributions", json!({ "slot": SLOT }));
        } else if method == "automation.changed" {
            self.changed(params, out);
        }
    }

    fn timer(&mut self, id: &str, out: &mut Outbox) {
        self.start(out);
        if id == RESYNC {
            self.resync(out);
        } else if id == RETRY {
            self.retry(out);
        }
    }

    /// The settings come with `initialize`: the first message, where the automations are listed
    /// with the output limit just read. A limit changed later lists them again: the agent is
    /// told it.
    fn settings(&mut self, values: &Value, out: &mut Outbox) {
        let before = self.limits.clone();
        self.limits.apply(values);
        if before != self.limits {
            out.event("limits", self.limits.to_value());
        }
        if before.max_output_kb != self.limits.max_output_kb {
            self.list_again(out);
        } else {
            self.start(out);
        }
        self.settings_listed();
    }
}
