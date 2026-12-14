//! The plugin's part of the protocol (wiki: Plugin runtime › Protocol), on `papote-plugin-sdk`'s
//! [`Plugin`]: the agent's tools (five that read, four that write: `tools.rs`; `finish`, which asks
//! the person: `finish_tool.rs`), and the Git tab's
//! handlers (`handlers.rs`), whose notices go out as `view.event` through the SDK's [`Outbox`],
//! and the methods of the core's `conversation.workingFolder` slot (`worktree.rs`).

use papote_plugin_sdk::{Outbox, Plugin, RpcError, ToolCall, ToolResult};
use serde_json::Value;

use crate::finish;
use crate::finish_tool;
use crate::git::{Git, Refusal, deadline_in, open_repo, working_folder, workspace_host_path};
use crate::handlers::{self, State};
use crate::host::Host;
use crate::limits::Limits;
use crate::tools;
use crate::worktree;

/// The key the core sets on a tool call to the conversation's working folder (wiki: Core slot
/// handlers › How the path reaches tools; proposed, not set by the core yet).
pub const WORKING_FOLDER: &str = "papote/workingFolder";
/// The key the core sets on every tool call to `{ id, title }` of the conversation calling it
/// (wiki: Plugin runtime): `git.commit` names it in its trailer.
pub const CONVERSATION: &str = "papote/conversation";
/// How long the read after a tool's write may take in all: the views' notice falls back to a
/// fingerprint of its own past it.
const AFTER_WRITE_MS: u64 = 10_000;

pub struct GitPlugin {
    host: Box<dyn Host>,
    pub limits: Limits,
    /// The workspace folder's host path, `/`-separated, once git has said it.
    workspace: Option<String>,
    handlers: State,
}

impl GitPlugin {
    pub fn new(host: Box<dyn Host>) -> Self {
        Self { host, limits: Limits::default(), workspace: None, handlers: State::default() }
    }

    fn run_tool(&mut self, name: &str, arguments: &Value, meta: &Value, out: &mut Outbox) -> Result<Value, String> {
        tools::check(name, arguments)?;
        if name == finish_tool::NAME {
            return self.run_finish(arguments, meta, out);
        }
        let (meta, conversation) = (meta[WORKING_FOLDER].as_str(), meta[CONVERSATION]["id"].as_str());
        let timeout = self.limits.timeout_read_ms;
        let workspace = self.workspace_path(None)?;
        let (cwd, top) = working_folder(&workspace, meta);
        let mut safe = vec![workspace.clone()];
        if top != workspace {
            safe.push(top.clone());
        }
        let mut git = Git::new(self.host.as_mut(), &cwd, safe, timeout);
        let repo = open_repo(&mut git, &workspace, &top)?;
        let answer = tools::call(&mut git, &repo, &self.limits, name, arguments, conversation)?;
        // A write that worked: the Changes pane (and, after a commit or a push, the branch
        // switcher) read the repository again, within [`AFTER_WRITE_MS`] so that a slow read
        // never takes the call past its 120 s after a write that worked.
        if tools::WRITES.contains(&name) {
            git.set_timeout(timeout);
            git.set_deadline(Some(deadline_in(AFTER_WRITE_MS)));
            out.event("changes", handlers::changed(&mut git, &workspace, &self.limits, &mut self.handlers));
            // The rail's badge counts the changes: the shell asks its handler again now.
            out.event("badge.changed", serde_json::json!({}));
            if matches!(name, "commit" | "push") {
                out.event("branch", serde_json::json!({ "method": name }));
            }
        }
        Ok(answer)
    }

    /// `git.finish`: asks the person, waits, ends the worktree (`finish_tool.rs`). An end that
    /// worked changed the branches and the workspace folder: the views read again.
    fn run_finish(&mut self, arguments: &Value, meta: &Value, out: &mut Outbox) -> Result<Value, String> {
        let workspace = self.workspace_path(None)?;
        let (answer, ended) = finish_tool::call(self.host.as_mut(), &workspace, &self.limits, arguments, meta)?;
        if ended {
            let mut git = handlers::git_for(self.host.as_mut(), &workspace, self.limits.timeout_read_ms, deadline_in(AFTER_WRITE_MS));
            out.event("changes", handlers::changed(&mut git, &workspace, &self.limits, &mut self.handlers));
            out.event("badge.changed", serde_json::json!({}));
            out.event("branch", serde_json::json!({ "method": finish::END }));
        }
        Ok(answer)
    }

    /// The workspace folder's host path, asked of git once per start.
    fn workspace_path(&mut self, deadline: Option<std::time::Instant>) -> Result<String, Refusal> {
        if let Some(path) = &self.workspace {
            return Ok(path.clone());
        }
        let path = workspace_host_path(self.host.as_mut(), self.limits.timeout_read_ms, deadline)?;
        self.workspace = Some(path.clone());
        Ok(path)
    }

    /// A handler of the Git tab, its git commands sharing the call's time.
    fn call_handler(&mut self, method: &str, params: &Value, out: &mut Outbox) -> Result<Value, String> {
        let deadline = handlers::deadline(method);
        let workspace = match self.workspace_path(Some(deadline)) {
            Ok(path) => path,
            Err(refusal) => return handlers::refused(method, refusal),
        };
        let mut git = handlers::git_for(self.host.as_mut(), &workspace, self.limits.timeout_read_ms, deadline);
        let answer = handlers::call(&mut git, &workspace, &self.limits, &mut self.handlers, method, params)?;
        if method == "changes"
            && let Some(data) = handlers::notice(&git, &mut self.handlers, &answer)
        {
            out.event("changes", data);
            out.event("badge.changed", serde_json::json!({}));
        }
        // A write that worked moved HEAD or the remote branches: the views read again.
        if handlers::WRITES.contains(&method) && answer["ok"] == serde_json::json!(true) {
            out.event("branch", serde_json::json!({ "method": method, "branch": answer["list"]["branch"], "head": answer["list"]["head"] }));
        }
        // A stage, unstage, commit or push that worked: the Changes pane of the folder it ran in
        // reads again, and after a commit or a push so does the branch switcher.
        if handlers::EDITS.contains(&method) && answer["ok"] == serde_json::json!(true) {
            let data = handlers::changed(&mut git, &workspace, &self.limits, &mut self.handlers);
            out.event("changes", data);
            out.event("badge.changed", serde_json::json!({}));
            if !answer["list"].is_null() {
                out.event("branch", serde_json::json!({ "method": method, "branch": answer["list"]["branch"], "head": answer["list"]["head"] }));
            }
        }
        Ok(answer)
    }

    /// A method the core calls on the filler of `conversation.workingFolder`: `worktree.create`
    /// and `worktree.resolve` (`worktree.rs`), `worktree.endPlan` and `worktree.end` (`finish.rs`).
    /// A worktree made or ended changes the branches: the branch switcher reads again.
    fn call_worktree(&mut self, method: &str, params: &Value, out: &mut Outbox) -> Result<Value, RpcError> {
        let deadline = handlers::deadline(method);
        let workspace = self.workspace_path(Some(deadline)).map_err(worktree::Failure::from)?;
        let mut git = handlers::git_for(self.host.as_mut(), &workspace, self.limits.timeout_read_ms, deadline);
        let answer = match method {
            finish::PLAN => finish::plan(&mut git, &workspace, &self.limits, &mut self.handlers.end_targets, params)?,
            finish::END => finish::end(&mut git, &workspace, &self.limits, &self.handlers.end_targets, params)?,
            _ => handlers::worktree(&mut git, &workspace, method, params)?,
        };
        if method == worktree::CREATE {
            out.event("branch", serde_json::json!({ "method": method }));
        }
        // An end commits, merges, pushes or removes a branch: the views read again.
        if method == finish::END {
            let data = handlers::changed(&mut git, &workspace, &self.limits, &mut self.handlers);
            out.event("changes", data);
            out.event("badge.changed", serde_json::json!({}));
            out.event("branch", serde_json::json!({ "method": method }));
        }
        Ok(answer)
    }
}

impl Plugin for GitPlugin {
    const NAME: &'static str = "git";
    const VERSION: &'static str = env!("CARGO_PKG_VERSION");
    const SETTINGS: bool = true;

    fn tools(&self) -> Value {
        tools::tools()
    }

    /// A tool's failure is a result with `isError`.
    fn call_tool(&mut self, call: ToolCall<'_>, out: &mut Outbox) -> Result<ToolResult, String> {
        self.run_tool(call.name, call.arguments, call.meta, out).map(|value| ToolResult::json(&value))
    }

    fn handle(&mut self, method: &str, params: &Value, out: &mut Outbox) -> Result<Value, RpcError> {
        if handlers::NAMES.contains(&method) {
            Ok(self.call_handler(method, params, out)?)
        } else if worktree::NAMES.contains(&method) || finish::NAMES.contains(&method) {
            self.call_worktree(method, params, out)
        } else {
            Err(RpcError::no_method(method))
        }
    }

    fn settings(&mut self, values: &Value, _out: &mut Outbox) {
        self.limits.apply(values);
    }
}
