//! The protocol part that is Files' own, on `papote-plugin-sdk` (which answers MCP's handshake,
//! `tools/list`, errors and settings): the five agent tools; the Files tab's handlers (among them `file.trash` and `file.restore`: the delete to the system trash, and its Undo); the
//! `shell.link`, `shell.search`, `shell.menu` and `shell.command` handlers. A tool's own failure
//! is a result with `isError`, as text; a handler's is a JSON-RPC error whose message the tab or
//! the shell shows.
//!
//! What Files sends unasked (a `view.event` for its view, `linksChanged` for the shell) goes
//! through the [`Outbox`], which the component sends after each answer.

use crate::actions;
use crate::bases::Bases;
use crate::browse;
use crate::decorations;
use crate::edit::{self, Planned};
use crate::editor;
use crate::extend::{self, Extensions, NoContributors, Slots};
use crate::find;
use crate::image;
use crate::limits::{Limits, OnDiskChange};
use crate::links;
use crate::proposals::{self, Proposals};
use crate::quick::{self, FileList};
use crate::read;
use crate::rg::{Budget, Programs, RunOutput};
use crate::root::{self, WORKING_FOLDER};
use crate::save;
use crate::search;
use crate::tools::tools;
use crate::trash::{NoTrash, Trash, Undos};
use crate::workspace::Workspace;
use papote_plugin_sdk::{Args, Outbox, Plugin, RpcError, ToolCall, ToolResult};
use serde_json::{Value, json};
use std::path::Path;
use std::time::{Duration, Instant};

/// The time the programs (rg) of one tool call may take between them: the call has 120 s.
const TOOL_PROGRAMS_MS: u64 = 100_000;
/// The same for a handler, which has 15 s: rg is stopped in time for the handler to answer.
const HANDLER_PROGRAMS_MS: u64 = 10_000;
/// `linksChanged` at most this often (wiki: Core slot handlers › The `file:` link).
pub const LINKS_CHANGED_EVERY: Duration = Duration::from_secs(2);

/// No program: every run says it is not there (a native test that gives none).
pub struct NoPrograms;

impl Programs for NoPrograms {
    fn run(&mut self, _: &Path, program: &str, _: &[String], _: Option<u32>) -> Result<RunOutput, String> {
        Err(format!("program-missing: {program}"))
    }
}

/// The plugin's state between messages. What must outlive a restart is in the plugin's data
/// folder (the base texts, the proposals); the rest is computed from the disk, the settings are
/// asked again, and a save in parts starts over.
pub struct Files {
    pub ws: Workspace,
    pub limits: Limits,
    save_parts: save::Parts,
    files: FileList,
    /// The texts of recent versions, for `editor.changes`.
    bases: Bases,
    /// The files with unsaved edits and the agent's edits held for them (decision 13).
    proposals: Proposals,
    /// A file was created, renamed or moved since `linksChanged` was last sent.
    links_dirty: bool,
    links_sent: Option<Instant>,
    /// The core's `slot.call`, for the editor's extensions and the save chain (the host's in the
    /// component, none in a native test unless one is given).
    pub slots: Box<dyn Slots>,
    /// The programs (`rg`) the runner runs.
    pub programs: Box<dyn Programs>,
    /// The host's system trash (`papote:trash`), none in a native test unless one is given.
    pub trash: Box<dyn Trash>,
    /// The deletes the host still holds an undo copy of.
    undos: Undos,
    /// The unsaved texts and contributors the editor's extensions keep between calls.
    extensions: Extensions,
    /// The workspace folder's host path, or why it could not be learnt: asked of `rg` once per
    /// start, at the first tool call that names a working folder ([`root`]).
    pub workspace_host: Option<Result<String, String>>,
}

impl Files {
    /// On the workspace folder, keeping what must last in `data` (`/data` in the component).
    pub fn new(ws: Workspace, data: &Path) -> Files {
        Files {
            bases: Bases::new(data.join("bases")),
            proposals: Proposals::new(data.join("proposals.json")),
            ws,
            limits: Limits::default(),
            save_parts: save::Parts::default(),
            files: FileList::default(),
            links_dirty: false,
            links_sent: None,
            slots: Box::new(NoContributors),
            programs: Box::new(NoPrograms),
            trash: Box::new(NoTrash),
            undos: Undos::default(),
            extensions: Extensions::default(),
            workspace_host: None,
        }
    }

    /// Runs a handler; `None` for a name that is none. Most fail with a message alone; `file.image`
    /// adds the reason a view acts on (`too-large`, `not-image`).
    fn dispatch(&mut self, method: &str, params: &Value, out: &mut Outbox) -> Option<Result<Value, RpcError>> {
        let started = Instant::now();
        let (ws, limits) = (&self.ws, &self.limits);
        let result = match method {
            "tree.list" => browse::list(ws, limits, params),
            "file.info" => browse::info(ws, limits, params),
            "file.image" => return Some(image::image(ws, params)),
            "editor.open" => editor::open(ws, limits, &self.bases, params),
            "editor.changes" => editor::changes(ws, limits, &self.bases, params),
            "editor.version" => editor::version(ws, params),
            "editor.dirty" => self.proposals.set_dirty(params),
            "editor.proposals" => self.proposals.pending(params),
            "editor.proposal" => self.proposals.settle(params),
            "proposal.open" => proposals::source(&mut self.proposals, &self.bases, "open", params),
            "proposal.read" => proposals::source(&mut self.proposals, &self.bases, "read", params),
            "editor.read" => editor::read(ws, params),
            "editor.find" => find::find(ws, params),
            "editor.save" => {
                let slots = &mut self.slots;
                let mut chain = |path: &str, text: &str| {
                    if limits.format_on_save {
                        extend::transform(slots.as_mut(), path, text)
                    } else {
                        Ok(None)
                    }
                };
                save::save(ws, limits, &self.bases, &mut self.save_parts, params, &mut chain)
            }
            "editor.options" => Ok(editor_options(limits)),
            "editor.extend" => {
                let r = self.extensions.extend(self.slots.as_mut(), params);
                self.contributors(r, out)
            }
            "tree.decorations" => Ok(decorations::decorations(self.slots.as_mut())),
            "editor.live" => {
                let r = self.extensions.live(self.slots.as_mut(), params, &|| started.elapsed());
                self.contributors(r, out)
            }
            "file.create" => {
                let r = actions::create_file(ws, params);
                self.changed(r)
            }
            "folder.create" => {
                let r = actions::create_folder(ws, params);
                self.changed(r)
            }
            "file.rename" => {
                let r = actions::rename(ws, params);
                if let Ok(v) = &r {
                    self.proposals
                        .moved("", v["from"].as_str().unwrap_or_default(), v["to"].as_str().unwrap_or_default());
                }
                self.changed(r)
            }
            "file.copy" => {
                let r = actions::copy(ws, params);
                self.changed(r)
            }
            "file.trash" => {
                let r = actions::trash(ws, self.trash.as_mut(), &mut self.undos, params);
                if let Ok(v) = &r {
                    self.proposals.gone("", v["path"].as_str().unwrap_or_default());
                }
                self.changed(r)
            }
            "file.restore" => {
                let r = actions::restore(self.trash.as_mut(), &mut self.undos, params);
                self.changed(r)
            }
            "files.find" => quick::find(
                ws,
                limits,
                &mut self.files,
                &mut Budget::new(self.programs.as_mut(), HANDLER_PROGRAMS_MS),
                params,
            ),
            "search.palette" => quick::palette(
                ws,
                limits,
                &mut self.files,
                &mut Budget::new(self.programs.as_mut(), HANDLER_PROGRAMS_MS),
                params,
            ),
            "search.run" => search_handler(ws, limits, &mut Budget::new(self.programs.as_mut(), HANDLER_PROGRAMS_MS), params, false),
            "search.file" => search_handler(ws, limits, &mut Budget::new(self.programs.as_mut(), HANDLER_PROGRAMS_MS), params, true),
            "links.resolve" => links::resolve(ws, params),
            "menu.run" => relay(actions::menu(ws, params), out),
            "command.run" => match actions::command(params) {
                Ok(actions::CommandAnswer::Relay(action)) => relay(Ok(action), out),
                Ok(actions::CommandAnswer::Route(route)) => Ok(json!({ "route": route })),
                Err(why) => Err(why),
            },
            _ => return None,
        };
        Some(result.map_err(RpcError::from))
    }

    /// After a call of the extensions: the view asks every slot again when their plugins changed.
    fn contributors(&mut self, result: Result<Value, String>, out: &mut Outbox) -> Result<Value, String> {
        if self.extensions.take_contributors_changed() {
            out.event("contributors", json!({}));
        }
        result
    }

    /// After a change of names on disk: the file list and the links on screen are stale.
    fn changed(&mut self, result: Result<Value, String>) -> Result<Value, String> {
        if result.is_ok() {
            self.files.drop_list();
            self.links_dirty = true;
        }
        result
    }

    /// Sends `linksChanged { schemes: ["file"] }` after a change of names, at most every 2 s; one
    /// held back goes with the first handler or tool call after that.
    fn flush_links(&mut self, out: &mut Outbox) {
        if self.links_dirty && self.links_sent.is_none_or(|at| at.elapsed() >= LINKS_CHANGED_EVERY) {
            self.links_dirty = false;
            self.links_sent = Some(Instant::now());
            out.links_changed(&["file"]);
        }
    }

    /// Runs a tool: its text, or its failure.
    fn run_tool(&mut self, call: &ToolCall<'_>, out: &mut Outbox) -> Result<String, String> {
        let args = Args::new(call.arguments);
        match call.name {
            "read" => read::read(&self.ws, &self.limits, &args),
            "search" => search::search(&self.ws, &self.limits, &mut Budget::new(self.programs.as_mut(), TOOL_PROGRAMS_MS), &args),
            name @ ("edit" | "write") => {
                let written = self.write_tool(name, &args, out);
                if written.as_ref().is_ok_and(|v| v["created"] == true) {
                    self.files.drop_list();
                    self.links_dirty = true;
                }
                written.map(|v| v.to_string())
            }
            "delete" => {
                let proposals = &self.proposals;
                let (answer, token) = edit::delete(&self.ws, &args, |rel| proposals.is_dirty(rel), self.trash.as_mut(), &mut self.undos)?;
                self.proposals.gone(answer["path"].as_str().unwrap_or_default());
                self.files.drop_list();
                self.links_dirty = true;
                // The Files tab closes the file's tab, lists its folder again and offers Undo.
                out.event("trashed", json!({ "path": answer["path"], "dir": false, "token": token }));
                Ok(answer.to_string())
            }
            other => Err(format!("Unknown tool {other}.")),
        }
    }

    /// `edit` or `write`: a file the Files tab has unsaved edits in is not written but held as a
    /// proposal (decision 13), and the view is told to show it; a file written is told to the view
    /// as `disk`, so an open editor brings the change in without waiting for its next look.
    fn write_tool(&mut self, name: &str, args: &Args, out: &mut Outbox) -> Result<Value, String> {
        let (proposals, bases) = (&mut self.proposals, &self.bases);
        let mut event: Option<(&str, String)> = None;
        let mut decide = |p: Planned| {
            let rel = p.rel.clone();
            let (kind, answer) = if proposals.is_dirty(&rel) {
                ("proposal", proposals.hold(p, bases))
            } else {
                ("disk", p.commit())
            };
            if answer.is_ok() {
                event = Some((kind, rel));
            }
            answer
        };
        let answer = if name == "edit" {
            edit::edit(&self.ws, &self.limits, args, &mut decide)
        } else {
            edit::write(&self.ws, &self.limits, args, &mut decide)
        };
        if let Some((kind, path)) = event {
            out.event(kind, json!({ "path": path }));
        }
        answer
    }
}

impl Plugin for Files {
    const NAME: &'static str = "files";
    const VERSION: &'static str = env!("CARGO_PKG_VERSION");
    const SETTINGS: bool = true;

    fn tools(&self) -> Value {
        tools()
    }

    fn call_tool(&mut self, call: ToolCall<'_>, out: &mut Outbox) -> Result<ToolResult, String> {
        let answer = self.run_tool(&call, out);
        self.flush_links(out);
        Ok(match answer {
            Ok(text) => ToolResult::text(text),
            Err(text) => ToolResult::error(text),
        })
    }

    fn handle(&mut self, method: &str, params: &Value, out: &mut Outbox) -> Result<Value, RpcError> {
        let answer = self.dispatch(method, params, out);
        self.flush_links(out);
        answer.ok_or_else(|| RpcError::no_method(method))?
    }

    /// Takes Papote's resolved settings.
    fn settings(&mut self, settings: &Value, out: &mut Outbox) {
        let changed = self.limits.apply(settings);
        if changed.iter().any(|k| matches!(*k, "exclude" | "respectGitignore")) {
            self.files.drop_list();
        }
        if changed
            .iter()
            .any(|k| matches!(*k, "liveDebounceMs" | "liveMaxKB" | "autoSave" | "autoSaveDelayMs" | "onDiskChange"))
        {
            out.event("options", editor_options(&self.limits));
        }
        if !changed.is_empty() {
            eprintln!("files: settings now in use: {changed:?}");
        }
    }
}

/// The editor's options from Files' settings, for the view: the widget's live options
/// (`EditorOptions`), the view's own auto save (`autoSave`, `autoSaveDelayMs`), and
/// `onDiskChange`, which the view reads for the words of a clash (`editor.changes` acts on it).
fn editor_options(limits: &Limits) -> Value {
    json!({
        "liveDebounceMs": limits.live_debounce_ms,
        "liveMaxKB": limits.live_max_kb,
        "autoSave": limits.auto_save,
        "autoSaveDelayMs": limits.auto_save_delay_ms,
        "onDiskChange": match limits.on_disk_change {
            OnDiskChange::Merge => "merge",
            OnDiskChange::Ask => "ask",
        },
    })
}

/// Sends the view the action a menu item or command asked for.
fn relay(result: Result<Value, String>, out: &mut Outbox) -> Result<Value, String> {
    out.event("action", result?);
    Ok(json!({}))
}

/// The Search side of the Files tab: `search.run { query, regex?, caseSensitive? }` counts per
/// file over the workspace, `search.file { path, query, … }` the matching lines of one file. The
/// agent's search, so the same skips (decision 12) and the same bounds.
fn search_handler(ws: &Workspace, limits: &Limits, programs: &mut dyn Programs, params: &Value, one: bool) -> Result<Value, String> {
    let given = Args::new(params);
    given.only_for(
        if one {
            &["path", "query", "regex", "caseSensitive"]
        } else {
            &["query", "regex", "caseSensitive"]
        },
        "this tool",
    )?;
    let mut args = json!({
        "query": given.string("query")?,
        "regex": given.flag("regex")?,
        "caseSensitive": given.flag("caseSensitive")?,
    });
    if one {
        args["path"] = json!(given.string("path")?);
    }
    search::search_value(ws, limits, programs, &Args::new(&args))
}
