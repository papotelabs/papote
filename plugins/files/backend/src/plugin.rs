//! The protocol part that is Files' own, on `papote-plugin-sdk` (which answers MCP's handshake,
//! `tools/list`, errors and settings): the five agent tools; the Files tab's handlers (among them `file.trash` and `file.restore`: the delete to the system trash, and its Undo); the
//! `shell.link`, `shell.search`, `shell.menu` and `shell.command` handlers. A tool's own failure
//! is a result with `isError`, as text; a handler's is a JSON-RPC error whose message the tab or
//! the shell shows.
//!
//! What Files sends unasked (a `view.event` for its view, `linksChanged` for the shell) goes
//! through the [`Outbox`], which the component sends after each answer.

use crate::actions;
use crate::apply_edits;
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
use crate::owners;
use crate::proposals::{self, Proposals};
use crate::quick::{self, FileList};
use crate::read;
use crate::rg::{Budget, Programs, RunOutput};
use crate::root::{self, WORKING_FOLDER, WORKTREE_GONE};
use crate::save;
use crate::search;
use crate::symbols;
use crate::tools::tools;
use crate::trash::{NoTrash, Trash, Undos};
use crate::workspace::Workspace;
use papote_plugin_sdk::{Args, Outbox, Plugin, RpcError, ToolCall, ToolResult};
use serde_json::{Value, json};
use std::borrow::Cow;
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
    /// The workspace folder's host path once learnt: asked of `rg` at the first tool call that
    /// names a working folder ([`root`]), and again at each later one while that fails.
    pub workspace_host: Option<String>,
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
        let (method, folder) = root::split_worktree(method);
        let (params, folder) = match take_folder(params, folder) {
            Ok(taken) => taken,
            Err(why) => return Some(Err(RpcError::invalid_params(why))),
        };
        let ws = match folder.as_deref() {
            None => self.ws.clone(),
            Some(slug) => match self.ws.under(slug) {
                Ok(ws) => ws,
                Err(why) => return Some(Err(RpcError::failed(why).with_data(json!({ "reason": WORKTREE_GONE })))),
            },
        };
        self.dispatch_in(&ws, method, &params, out)
    }

    /// Runs a handler in the root `ws`: the workspace folder, or the worktree the view shows.
    fn dispatch_in(&mut self, ws: &Workspace, method: &str, params: &Value, out: &mut Outbox) -> Option<Result<Value, RpcError>> {
        let started = Instant::now();
        let limits = &self.limits;
        let result = match method {
            "tree.list" => browse::list(ws, limits, params),
            "file.info" => browse::info(ws, limits, params),
            "file.image" => return Some(image::image(ws, params)),
            "editor.open" => editor::open(ws, limits, &self.bases, params),
            "editor.changes" => editor::changes(ws, limits, &self.bases, params),
            "editor.version" => editor::version(ws, params),
            "editor.dirty" => self.proposals.set_dirty(&ws.folder, params),
            "editor.proposals" => self.proposals.pending(&ws.folder, params),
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
                let r = self.extensions.extend(self.slots.as_mut(), &ws.folder, params);
                self.contributors(r, out)
            }
            "editor.applyEdits" => {
                let r = apply_edits::apply_edits(ws, params);
                if let Ok(v) = &r {
                    for w in v["written"].as_array().into_iter().flatten() {
                        out.event("disk", notice(&ws.folder, json!({ "path": w["path"] })));
                    }
                }
                r
            }
            "symbols.search" => symbols::search(self.slots.as_mut(), params),
            "tree.decorations" => Ok(decorations::decorations(self.slots.as_mut())),
            "editor.live" => {
                let r = self.extensions.live(self.slots.as_mut(), &ws.folder, params, &|| started.elapsed());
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
                let r = self
                    .refuse_dirty_elsewhere(ws, params, "from", "rename")
                    .and_then(|()| actions::rename(ws, params));
                if let Ok(v) = &r {
                    self.proposals
                        .moved(&ws.folder, v["from"].as_str().unwrap_or_default(), v["to"].as_str().unwrap_or_default());
                }
                self.changed(r)
            }
            "file.copy" => {
                let r = actions::copy(ws, params);
                self.changed(r)
            }
            "file.trash" => {
                let r = self
                    .refuse_dirty_elsewhere(ws, params, "path", "delete")
                    .and_then(|()| actions::trash(ws, self.trash.as_mut(), &mut self.undos, params));
                if let Ok(v) = &r {
                    self.proposals.gone(&ws.folder, v["path"].as_str().unwrap_or_default());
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

    /// `file.rename` or `file.trash` (`verb`) of the path in `params[key]` is refused while it
    /// holds unsaved edits in a root the Files tab keeps but does not show (whose buffer would
    /// stay on the old path). The root shown refuses its own dirty files in the view, and its
    /// marks follow a rename ([`Proposals::moved`]).
    fn refuse_dirty_elsewhere(&self, ws: &Workspace, params: &Value, key: &str, verb: &str) -> Result<(), String> {
        let Some(target) = params[key].as_str().and_then(|f| ws.resolve(f).ok()) else {
            return Ok(()); // The action says what is wrong with it.
        };
        match self.proposals.dirty_elsewhere(&ws.folder, &target.rel) {
            Some((folder, path)) => {
                let shown = if folder.is_empty() { path } else { format!("{folder}/{path}") };
                Err(format!(
                    "{shown} has unsaved edits in the Files tab: save or drop them before you {verb} {}; nothing was changed",
                    target.rel
                ))
            }
            None => Ok(()),
        }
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

    /// Runs a tool: its text, or its failure. It works in the call's root: the conversation's
    /// working folder (`_meta["papote/workingFolder"]`) when it lies inside the workspace folder.
    fn run_tool(&mut self, call: &ToolCall<'_>, out: &mut Outbox) -> Result<String, String> {
        let args = Args::new(call.arguments);
        let ws = self.root_of(call.meta[WORKING_FOLDER].as_str())?;
        match call.name {
            "read" => read::read(&ws, &self.limits, &args),
            "search" => search::search(&ws, &self.limits, &mut Budget::new(self.programs.as_mut(), TOOL_PROGRAMS_MS), &args),
            name @ ("edit" | "write") => {
                let written = self.write_tool(&ws, name, &args, owners::conversation_of(call.meta), out);
                if written.as_ref().is_ok_and(|v| v["created"] == true) {
                    self.files.drop_list();
                    self.links_dirty = true;
                }
                written.map(|v| v.to_string())
            }
            "delete" => {
                let proposals = &self.proposals;
                let dirty = |rel: &str| proposals.is_dirty(&ws.folder, rel);
                let (answer, token) = edit::delete(&ws, &args, dirty, self.trash.as_mut(), &mut self.undos)?;
                self.proposals.gone(&ws.folder, answer["path"].as_str().unwrap_or_default());
                if let Some(store) = owners::Store::open(&self.ws.root) {
                    store.forget(&ws.folder, answer["path"].as_str().unwrap_or_default());
                }
                self.files.drop_list();
                self.links_dirty = true;
                // The Files tab closes the file's tab, lists its folder again and offers Undo.
                out.event("trashed", notice(&ws.folder, json!({ "path": answer["path"], "dir": false, "token": token })));
                Ok(answer.to_string())
            }
            other => Err(format!("Unknown tool {other}.")),
        }
    }

    /// The root of a tool call whose working folder is `meta` (a host path), learning the
    /// workspace folder's host path from `rg` the first time a call names one ([`root`]). Only a
    /// path learnt is kept: a failed probe (rg missing or slow) is tried again at the next call.
    fn root_of(&mut self, meta: Option<&str>) -> Result<Workspace, String> {
        if meta.is_none_or(|m| m.trim().is_empty()) {
            return Ok(self.ws.clone());
        }
        let host = match &self.workspace_host {
            Some(host) => host,
            None => match workspace_host_path(&self.ws, self.programs.as_mut()) {
                Ok(host) => self.workspace_host.insert(host),
                Err(why) => {
                    eprintln!("files: the workspace folder's host path is unknown: {why}");
                    return root::working_root(&self.ws, Err(&why), meta);
                }
            },
        };
        root::working_root(&self.ws, Ok(host), meta)
    }

    /// `edit` or `write` in the root `ws`: a file the Files tab has unsaved edits in is not
    /// written but held as a proposal (decision 13), and the view is told to show it; a file
    /// written is told to the view as `disk`, so an open editor brings the change in without
    /// waiting for its next look. The file is dirty whichever root the tab shows it from (a
    /// worktree's, or the workspace folder's `.papote/work/<slug>/…`): the proposal goes to that one.
    /// A file written for a conversation (`who`) records the lines it changed ([`owners`]).
    fn write_tool(&mut self, ws: &Workspace, name: &str, args: &Args, who: Option<&str>, out: &mut Outbox) -> Result<Value, String> {
        let (proposals, bases) = (&mut self.proposals, &self.bases);
        let store = who.and_then(|_| owners::Store::open(&self.ws.root));
        let mut event: Option<(&str, String, String)> = None;
        let mut decide = |p: Planned| {
            let (kind, (folder, path), answer) = match proposals.dirty_in(&ws.folder, &p.rel) {
                Some(at) => ("proposal", at.clone(), proposals.hold((&at.0, &at.1), p, bases)),
                None => {
                    let key = (ws.folder.clone(), p.rel.clone());
                    let hunk = store
                        .as_ref()
                        .and_then(|_| owners::hunk_of(&String::from_utf8_lossy(&p.before), &String::from_utf8_lossy(&p.after)));
                    let answer = p.commit();
                    if let (Ok(_), Some(store), Some(who), Some(hunk)) = (&answer, &store, who, hunk)
                        && let Err(why) = store.record(&key.0, &key.1, hunk, who, owners::now_secs())
                    {
                        // The write is done: a record that fails never fails it.
                        eprintln!("files: the line owners were not saved: {why}");
                    }
                    ("disk", key, answer)
                }
            };
            if answer.is_ok() {
                event = Some((kind, folder, path));
            }
            answer
        };
        let answer = if name == "edit" {
            edit::edit(ws, &self.limits, args, &mut decide)
        } else {
            edit::write(ws, &self.limits, args, &mut decide)
        };
        if let Some((kind, folder, path)) = event {
            out.event(kind, notice(&folder, json!({ "path": path })));
        }
        answer
    }
}

/// The view's `folder` taken out of a handler's `params` (each handler checks its own keys), with
/// the worktree it names: the one of the handler's name (`wt.s<slug>.`) first, else `folder`'s
/// slug; none for an absent, `null` or empty `folder`.
fn take_folder(params: &Value, named: Option<String>) -> Result<(Cow<'_, Value>, Option<String>), String> {
    let Some(given) = params.get("folder") else {
        return Ok((Cow::Borrowed(params), named));
    };
    let slug = match given {
        Value::Null => None,
        Value::String(s) if s.is_empty() => None,
        Value::String(s) => Some(s.clone()),
        _ => return Err("folder must be a worktree's name, or null".to_owned()),
    };
    let mut rest = params.clone();
    if let Some(map) = rest.as_object_mut() {
        map.remove("folder");
    }
    Ok((Cow::Owned(rest), named.or(slug)))
}

/// A notice to the view about a file of the root `folder` ([`Workspace::folder`]): with that
/// `folder` when it is not the workspace folder, so that a view acts on it only while it shows
/// that root.
fn notice(folder: &str, mut data: Value) -> Value {
    if !folder.is_empty() {
        data["folder"] = json!(folder);
    }
    data
}

/// The workspace folder's host path: `rg` names back the path the runner put in place of
/// `${workspace}` ([`root::probe_args`]).
fn workspace_host_path(ws: &Workspace, programs: &mut dyn Programs) -> Result<String, String> {
    let out = programs.run(&ws.root, "rg", &root::probe_args(), Some(10_000))?;
    root::parse_probe(&String::from_utf8_lossy(&out.stderr)).ok_or_else(|| "rg did not name the workspace folder back".to_owned())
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
        if changed.iter().any(|k| {
            matches!(
                *k,
                "liveDebounceMs" | "liveMaxKB" | "inlayHints" | "autoSave" | "autoSaveDelayMs" | "onDiskChange"
            )
        }) {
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
        "inlayHints": limits.inlay_hints,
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
