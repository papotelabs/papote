//! The plugin's handlers (wiki: Terminal plugin, build step 16). The Terminal tab calls them; each
//! forwards to one request of the core's `terminal.*` family with `"v": 1`. The tab is marked
//! `actsForPerson`, so the core acts for the person while serving its calls and refuses them from
//! any other view. The plugin never names the owner: an `owner` param is refused here, as the core
//! refuses it.
//!
//! Around the requests the plugin keeps three things of its own: the tab layout in its data folder
//! ([`Layout`], read with `layout`, its order set with `order`, a tab started anew with `restart`
//! and ended tabs dropped with `forget`), the count of running sessions for the status item ([`status`]) and the widget's
//! props from the settings ([`look`], handler `look`). And the person's custom profiles
//! ([`custom`]: `custom_profiles`, `save_profile`, `remove_profile`), merged into `list_profiles`
//! and resolved by `create` and `restart`; the tab's handlers only, never an agent's tool.
//!
//! The agents' tools (step 20a, [`tools`], run by [`Terminal::tool`]) share no code path with
//! the handlers above: they list the core's detected profiles alone and refuse a `custom:` id.

use crate::core::{Core, TERMINAL_API, TERMINAL_SESSIONS_CHANGED, ask};
use crate::custom::{Custom, Store};
use crate::layout::{Layout, Tab};
use crate::look;
use crate::menu;
use crate::status;
use crate::tools;
use papote_plugin_sdk::{Args, Outbox, RpcError, ToolResult};
use serde_json::{Map, Value, json};

/// One handler the tab calls: its name, the core method it sends and the params it passes on.
pub struct Call {
    /// The handler's name, as the view calls it.
    pub handler: &'static str,
    /// The core method.
    pub method: &'static str,
    /// The params passed on to the core; any other is refused before asking.
    pub params: &'static [&'static str],
}

/// The handlers that forward to the core. `terminal.write`, `read` and `resize` are not here:
/// the person types and resizes through the widget's own wire, and agents get them as tools
/// (steps 20 to 22).
pub const CALLS: &[Call] = &[
    Call { handler: "list_profiles", method: "terminal.list_profiles", params: &["refresh"] },
    Call { handler: "list_sessions", method: "terminal.list_sessions", params: &["all"] },
    Call { handler: "create", method: "terminal.create", params: &["profile", "cwd", "name", "cols", "rows"] },
    Call { handler: "close", method: "terminal.close", params: &["session", "force"] },
    Call { handler: "rename", method: "terminal.rename", params: &["session", "name"] },
    Call { handler: "share", method: "terminal.share", params: &["session", "share"] },
    Call { handler: "hold", method: "terminal.hold", params: &["session"] },
    Call { handler: "release", method: "terminal.release", params: &["session"] },
];

pub struct Terminal {
    core: Box<dyn Core>,
    layout: Layout,
    /// The person's custom profiles, in the same data folder.
    custom: Store,
    /// Running sessions, as the core last pushed them; `None` until its first notification.
    running: Option<usize>,
    /// The workspace, from the last handler that named it (the status item's, a command's).
    workspace: Option<String>,
    /// The widget's props from the settings ([`look`]); empty until Papote sent them.
    look: Value,
    /// The tokens New terminal put in the tab's route (`?new=<token>`), each starting one session:
    /// a link that only says `new=1` (in an agent's reply, a Markdown file) starts nothing.
    new_tokens: Vec<String>,
}

/// The most tokens of New terminal kept before the oldest is dropped.
const MAX_NEW_TOKENS: usize = 8;

/// A token nobody can guess: 32 hex digits from the standard library's random hash keys.
fn new_token() -> String {
    use std::hash::{BuildHasher, Hasher, RandomState};
    let state = RandomState::new();
    (0..2u8)
        .map(|round| {
            let mut hasher = state.build_hasher();
            hasher.write_u8(round);
            format!("{:016x}", hasher.finish())
        })
        .collect()
}

impl Terminal {
    /// The plugin over `core`, its layout kept in `data`.
    pub fn new(core: Box<dyn Core>, data: impl Into<std::path::PathBuf>) -> Terminal {
        let data = data.into();
        Terminal { core, custom: Store::open(&data), layout: Layout::open(data), running: None, workspace: None, look: json!({}), new_tokens: Vec::new() }
    }

    /// The layout, for a test to look into.
    pub fn layout(&self) -> &Layout {
        &self.layout
    }

    /// Answers handler `method`; a menu item goes to the view through `out`.
    pub fn handle(&mut self, method: &str, params: &Value, out: &mut Outbox) -> Result<Value, RpcError> {
        // Papote names the workspace to a status handler and a command; a view's call does not.
        if matches!(method, "status" | "newTerminal")
            && let Some(ws) = params.get("workspace").and_then(Value::as_str)
        {
            self.workspace = Some(ws.to_owned());
        }
        match method {
            "status" => Ok(status::value(self.running, self.workspace.as_deref())),
            "newTerminal" => self.new_terminal(),
            "take_new" => {
                let args = Args::new(params);
                args.only_for(&["token"], method).map_err(RpcError::invalid_params)?;
                let token = args.string("token").map_err(RpcError::invalid_params)?;
                let at = self.new_tokens.iter().position(|t| t == token);
                Ok(json!({ "start": at.map(|at| self.new_tokens.remove(at)).is_some() }))
            }
            "layout" => {
                Args::new(params).only(&[]).map_err(RpcError::invalid_params)?;
                Ok(self.layout.to_json())
            }
            "order" => {
                let sessions = sessions_of(params, "order").map_err(RpcError::invalid_params)?;
                self.place(&sessions)?;
                self.layout.reorder(&sessions);
                Ok(self.layout.to_json())
            }
            "restart" => self.restart(params),
            "forget" => {
                let sessions = sessions_of(params, "forget").map_err(RpcError::invalid_params)?;
                self.layout.forget(&sessions);
                Ok(self.layout.to_json())
            }
            "look" => {
                Args::new(params).only(&[]).map_err(RpcError::invalid_params)?;
                Ok(self.look.clone())
            }
            "custom_profiles" => {
                Args::new(params).only_for(&[], method).map_err(RpcError::invalid_params)?;
                Ok(self.custom.to_json())
            }
            "save_profile" => self.save_profile(params),
            "remove_profile" => {
                let args = Args::new(params);
                args.only_for(&["id"], method).map_err(RpcError::invalid_params)?;
                let id = args.string("id").map_err(RpcError::invalid_params)?;
                let removed = self.custom.remove(id).map_err(RpcError::failed)?;
                Ok(json!({ "removed": removed, "profiles": self.custom.to_json()["profiles"] }))
            }
            menu::HANDLER => {
                out.event(menu::EVENT, menu::action(params).map_err(RpcError::invalid_params)?);
                Ok(json!({}))
            }
            _ => match CALLS.iter().find(|c| c.handler == method) {
                Some(call) => self.forward(call, params),
                None => Err(RpcError::no_method(method)),
            },
        }
    }

    /// Runs the agent tool `name` ([`tools`]): its arguments checked, one core request, the core's
    /// answer as the result. Kept apart from [`Terminal::forward`] on purpose: the tools never
    /// resolve a custom profile ([`Store::create_params`]), never add one to `list_profiles`, and
    /// leave the person's tab layout alone (an agent's session has no tab of the layout until the
    /// person moves it, through the tab's `order`).
    pub fn tool(&mut self, name: &str, arguments: &Value) -> ToolResult {
        let Some(tool) = tools::find(name) else {
            return ToolResult::error(format!("Unknown tool {name}."));
        };
        let answer = tool.params(arguments).and_then(|params| ask(self.core.as_mut(), tool.method, &params));
        match answer {
            Ok(answer) => ToolResult::json(&answer),
            Err(why) => ToolResult::error(why),
        }
    }

    /// Takes the resolved settings: the widget's props, told to the running views when they changed.
    pub fn settings(&mut self, values: &Value, out: &mut Outbox) {
        let look = look::of(values);
        if look != self.look {
            self.look = look;
            out.event(look::EVENT, self.look.clone());
        }
    }

    /// The command **New terminal**: the tab, asked to open a session of the default profile.
    /// A command's handler names no view, so the core would refuse it a session: the tab, which
    /// acts for the person, creates it (step 17 reads `new=<token>`, and `take_new` says whether
    /// the token is one this command gave: a session starts only for the person's command).
    fn new_terminal(&mut self) -> Result<Value, RpcError> {
        let Some(route) = self.workspace.as_deref().and_then(status::route) else {
            return Err(RpcError::invalid_params("newTerminal: the workspace is missing or not a workspace slug"));
        };
        let token = new_token();
        if self.new_tokens.len() >= MAX_NEW_TOKENS {
            self.new_tokens.remove(0);
        }
        self.new_tokens.push(token.clone());
        Ok(json!({ "route": format!("{route}?new={token}") }))
    }

    /// The core's sessions, as the person sees them (`terminal.list_sessions`).
    fn core_sessions(&mut self, handler: &str) -> Result<Vec<Value>, RpcError> {
        let answer =
            ask(self.core.as_mut(), "terminal.list_sessions", &json!({ "v": TERMINAL_API })).map_err(|why| RpcError::failed(format!("{handler}: {why}")))?;
        Ok(answer["sessions"].as_array().cloned().unwrap_or_default())
    }

    /// Gives a tab to each of `sessions` that has none and the core lists: an agent's session the
    /// person moved, which from now on keeps its place (decision 23, 2026-12-05). The core is asked
    /// only when an id has no tab; one it does not list (closed meanwhile) is left out.
    fn place(&mut self, sessions: &[&str]) -> Result<(), RpcError> {
        let missing = self.layout.untabbed(sessions);
        if missing.is_empty() {
            return Ok(());
        }
        let rows = self.core_sessions("order")?;
        self.layout.sync(&rows);
        for row in rows {
            if let Some(tab) = Tab::from_core(&row).filter(|t| missing.contains(&t.session.as_str())) {
                self.layout.add(tab);
            }
        }
        Ok(())
    }

    /// `restart { session }`: a new session of the person's with the profile, folder and name of
    /// `session` (one that ended, with a server restart or by itself), in its tab's place. Those are
    /// the layout's; an agent's session without a tab (never moved) gives the core's, and the new
    /// session goes at the end of the layout. The core's `terminal.create` answer is the handler's.
    /// An old session the core still holds (its program exited) is the view's to close.
    fn restart(&mut self, params: &Value) -> Result<Value, RpcError> {
        let args = Args::new(params);
        args.only_for(&["session"], "restart").map_err(RpcError::invalid_params)?;
        let old = args.string("session").map_err(RpcError::invalid_params)?;
        let tab = match self.layout.find(old) {
            Some(tab) => tab.clone(),
            None => self
                .core_sessions("restart")?
                .iter()
                .filter_map(Tab::from_core)
                .find(|t| t.session == old)
                .ok_or_else(|| RpcError::invalid_params(format!("restart: no tab of {old} is kept")))?,
        };
        let mut create = json!({ "v": TERMINAL_API, "profile": tab.profile, "cwd": tab.cwd });
        if let Some(name) = &tab.name {
            create["name"] = json!(name);
        }
        // A custom profile starts as the store has it now; a removed one is refused, saying so.
        self.custom.create_params(&mut create).map_err(|why| RpcError::failed(format!("restart: {why}")))?;
        let answer = ask(self.core.as_mut(), "terminal.create", &create).map_err(RpcError::failed)?;
        match Tab::from_core(&answer) {
            Some(tab) => {
                self.sync_when_full();
                self.layout.replace(old, tab);
            }
            None => eprintln!("terminal: terminal.create answered no session to keep in the layout: {answer}"),
        }
        Ok(answer)
    }

    /// `save_profile { profile: { id?, name, program, args?, cwd?, env?, icon? } }`: a new custom
    /// profile without `id`, else the one of that id changed. Checked with the core's limits; the
    /// refusal names the field. Answers `{ profile, profiles }`, the profile with its id.
    fn save_profile(&mut self, params: &Value) -> Result<Value, RpcError> {
        Args::new(params).only_for(&["profile"], "save_profile").map_err(RpcError::invalid_params)?;
        let profile = Custom::parse(&params["profile"]).map_err(|why| RpcError::invalid_params(format!("save_profile: {why}")))?;
        let saved = self.custom.save(profile).map_err(|why| RpcError::failed(format!("save_profile: {why}")))?;
        Ok(json!({ "profile": saved.to_json(), "profiles": self.custom.to_json()["profiles"] }))
    }

    /// Sends `call` to the core with the view's params, then keeps the layout and the count.
    fn forward(&mut self, call: &Call, params: &Value) -> Result<Value, RpcError> {
        let mut core_params = params_of(call, params).map_err(RpcError::invalid_params)?;
        if call.handler == "create" {
            self.custom.create_params(&mut core_params).map_err(|why| RpcError::failed(format!("create: {why}")))?;
        }
        let mut answer = ask(self.core.as_mut(), call.method, &core_params).map_err(RpcError::failed)?;
        match call.handler {
            // The tab's + menu: the core's detected profiles, then the person's own. The agents'
            // `list_profiles` ([`Terminal::tool`]) gives the core's alone.
            "list_profiles" => {
                if let Some(list) = answer.get_mut("profiles").and_then(Value::as_array_mut) {
                    list.extend(self.custom.profiles().iter().map(Custom::to_listed));
                }
            }
            "list_sessions" => self.listed(&answer),
            "create" => match Tab::from_core(&answer) {
                Some(tab) => {
                    self.sync_when_full();
                    self.layout.add(tab);
                }
                None => eprintln!("terminal: terminal.create answered no session to keep in the layout: {answer}"),
            },
            "close" => {
                if let Some(session) = params["session"].as_str() {
                    self.layout.remove(session);
                }
            }
            _ => {}
        }
        Ok(answer)
    }

    /// Before a tab is added to a full layout: the core's sessions as they are now, so the room
    /// made is a tab whose session no longer runs. A failure leaves the last listing's.
    fn sync_when_full(&mut self) {
        if !self.layout.is_full() {
            return;
        }
        match self.core_sessions("create") {
            Ok(rows) => self.layout.sync(&rows),
            Err(why) => eprintln!("terminal: the sessions could not be listed to make room in the layout: {}", why.message),
        }
    }

    /// Takes a `terminal.list_sessions` answer: the layout follows it. The count is not read
    /// here: it is the core's push ([`Terminal::notification`]).
    fn listed(&mut self, answer: &Value) {
        let rows = answer["sessions"].as_array().map(Vec::as_slice).unwrap_or_default();
        self.layout.sync(rows);
    }

    /// Hears a notification of the core: `terminal.sessions_changed` gives the running count,
    /// and the status item is told when it changed. Any other is ignored.
    pub fn notification(&mut self, method: &str, params: &Value, out: &mut Outbox) {
        if method != TERMINAL_SESSIONS_CHANGED {
            return;
        }
        let Some(running) = params["running"].as_u64().and_then(|n| usize::try_from(n).ok()) else {
            eprintln!("terminal: {method} without a running count: {params}");
            return;
        };
        if self.running != Some(running) {
            self.running = Some(running);
            out.status(status::ITEM, status::value(self.running, self.workspace.as_deref()));
        }
        // The views list the sessions again on this, instead of on a timer. The core sends it
        // when a session starts, ends or is closed, a burst merged, and once per start.
        let ended = params["ended"].as_u64().unwrap_or(0);
        out.event(SESSIONS_EVENT, json!({ "running": running, "ended": ended }));
    }
}

/// The view event the views list the sessions again on: the core's `terminal.sessions_changed`.
pub const SESSIONS_EVENT: &str = "sessions";

/// The most ids an `order` takes: more than any strip holds (the core's `maxSessions` is 64).
const MAX_ORDER: usize = 256;

/// The ids of `<handler> { sessions: [id] }` (`order`, `forget`), in their order; refused when not
/// a list of ids.
pub fn sessions_of<'a>(params: &'a Value, handler: &str) -> Result<Vec<&'a str>, String> {
    Args::new(params).only_for(&["sessions"], handler)?;
    let list = params["sessions"].as_array().ok_or_else(|| format!("{handler}: sessions must be a list of session ids"))?;
    if list.len() > MAX_ORDER {
        return Err(format!("{handler}: at most {MAX_ORDER} sessions"));
    }
    list.iter().map(|v| v.as_str().filter(|s| !s.is_empty()).ok_or_else(|| format!("{handler}: a session id is not a non-empty string"))).collect()
}

/// The core's params for `call`: the view's params, only those `call` passes on, plus `"v"`.
pub fn params_of(call: &Call, params: &Value) -> Result<Value, String> {
    Args::new(params).only_for(call.params, call.handler)?;
    let mut core = match params {
        Value::Object(map) => map.clone(),
        _ => Map::new(),
    };
    // `_meta` is the host's (`papote/actsForPerson` on a call from the tab): the core's
    // `terminal.*` methods take no such field and refuse it.
    core.retain(|k, v| k != "_meta" && !v.is_null());
    core.insert("v".into(), json!(TERMINAL_API));
    Ok(Value::Object(core))
}
