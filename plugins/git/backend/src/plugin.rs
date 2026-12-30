//! The plugin's part of the protocol (wiki: Plugin runtime › Protocol), on `papote-plugin-sdk`'s
//! [`Plugin`]: the agent's tools (five that read, four that write: `tools.rs`; `create_pull_request`,
//! which asks GitHub: `pull_request.rs`; `show_changes`, which leaves a card: `show_tool.rs`), and the Git tab's
//! handlers (`handlers.rs`), whose notices go out as `view.event` through the SDK's [`Outbox`],
//! and the methods of the core's `conversation.workingFolder` slot (`worktree.rs`).

use papote_plugin_sdk::{Outbox, Plugin, RpcError, ToolCall, ToolResult};
use serde_json::Value;

use std::time::{Duration, Instant};

use crate::finish;
use crate::git::{Git, Refusal, WORKSPACE, deadline_in, open_repo, working_folder, workspace_host_path};
use crate::handlers::{self, State};
use crate::host::Host;
use crate::limits::Limits;
use crate::pr_states::{self, Pace};
use crate::pull_request;
use crate::pulls;
use crate::review;
use crate::show;
use crate::show_tool;
use crate::tools;
use crate::worktree;

/// The key the core sets on a tool call to the conversation's working folder (wiki: Core slot
/// handlers › How the path reaches tools; proposed, not set by the core yet).
pub const WORKING_FOLDER: &str = "papote/workingFolder";
/// The key the core sets on every tool call to `{ id, title }` of the conversation calling it
/// (wiki: Plugin runtime): `git.commit` names it in its trailer, `git.create_pull_request` at
/// the end of the pull request's body.
pub const CONVERSATION: &str = "papote/conversation";
/// How long the read after a tool's write may take in all: the views' notice falls back to a
/// fingerprint of its own past it.
const AFTER_WRITE_MS: u64 = 10_000;
/// The time a tool call's git commands share: under the core's 120 s limit for a tool call.
pub const TOOL_MS: u64 = 110_000;

pub struct GitPlugin {
    host: Box<dyn Host>,
    pub limits: Limits,
    /// The workspace folder's host path, `/`-separated, once git has said it.
    workspace: Option<String>,
    handlers: State,
    /// When the pull request pills were last brought up to date ([`pr_states::Pace`]).
    pills: Pace,
}

impl GitPlugin {
    pub fn new(host: Box<dyn Host>) -> Self {
        Self { host, limits: Limits::default(), workspace: None, handlers: State::default(), pills: Pace::default() }
    }

    /// After a call that was answered: brings the pull request pills up to date
    /// ([`pr_states::sweep`]) when the last time was a minute ago or never, which is how the
    /// plugin learns the conversation list may have been opened (the core tells a backend nothing
    /// then). `started` is when the call began and `budget_ms` the time it has: a slow one is not
    /// made slower, and the sweep ends before the call's time does ([`pr_states::sweep_end`]).
    fn tend_pills(&mut self, started: Instant, budget_ms: u64) {
        let now = self.host.now();
        if now.saturating_duration_since(started) > pr_states::TOO_SLOW {
            return;
        }
        let Some(end) = pr_states::sweep_end(now, started + Duration::from_millis(budget_ms)) else { return };
        if !self.pills.take(now) {
            return;
        }
        let mut git = Git::new(self.host.as_mut(), WORKSPACE, Vec::new(), self.limits.timeout_read_ms).until(Some(end));
        pr_states::sweep(&mut git, &mut self.handlers.turns);
    }

    fn run_tool(&mut self, name: &str, arguments: &Value, meta: &Value, out: &mut Outbox) -> Result<Value, String> {
        tools::check(name, arguments)?;
        let (meta, conversation) = (meta[WORKING_FOLDER].as_str(), meta[CONVERSATION]["id"].as_str());
        let timeout = self.limits.timeout_read_ms;
        let workspace = self.workspace_path(None)?;
        let (cwd, top) = working_folder(&workspace, meta)?;
        let mut safe = vec![workspace.clone()];
        if top != workspace {
            safe.push(top.clone());
        }
        // Every git command of the call shares [`TOOL_MS`], so a push cannot run past the core's 120 s.
        let mut git = Git::new(self.host.as_mut(), &cwd, safe, timeout).until(Some(deadline_in(TOOL_MS)));
        let repo = open_repo(&mut git, &workspace, &top)?;
        let answer = tools::call(&mut git, &repo, &self.limits, name, arguments, conversation);
        // A write that worked, or a push made on the way to a pull request, even one GitHub then
        // refused: the Changes pane (and, after a commit or a push, the branch switcher) read
        // the repository again, within [`AFTER_WRITE_MS`] and never past the call's [`TOOL_MS`],
        // so that a slow read never takes the call past its 120 s after a write that worked.
        if (answer.is_ok() && tools::WRITES.contains(&name)) || git.pushed {
            git.set_timeout(timeout);
            git.set_deadline(Some(git.sooner(AFTER_WRITE_MS)));
            out.event("changes", handlers::changed(&mut git, &workspace, &self.limits, &mut self.handlers));
            // The rail's badge counts the changes: the shell asks its handler again now.
            out.event("badge.changed", serde_json::json!({}));
            if matches!(name, "commit" | "push") || git.pushed {
                out.event("branch", serde_json::json!({ "method": name }));
            }
        }
        answer
    }

    /// `git.show_changes` (`show_tool.rs`): its result carries a card, and the folder it shows is
    /// the one it names, so it does not open the call's working folder first: an agent whose own
    /// worktree is gone can still show the main checkout.
    fn show_changes(&mut self, arguments: &Value, meta: &Value) -> Result<ToolResult, String> {
        tools::check(show_tool::NAME, arguments)?;
        let workspace = self.workspace_path(None)?;
        let own = working_folder(&workspace, meta[WORKING_FOLDER].as_str()).map_err(String::from).and_then(|(_, top)| show::own_folder(&workspace, &top));
        let mut git = Git::new(self.host.as_mut(), WORKSPACE, vec![workspace.clone()], self.limits.timeout_read_ms).until(Some(deadline_in(TOOL_MS)));
        show_tool::call(&mut git, &workspace, &self.limits, arguments, own)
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
        // The Review pane and the tab are two views: what one tells the other goes through here.
        if method == review::SHARE {
            out.event(review::SHARED, review::share(params)?);
            return Ok(serde_json::json!({ "state": "ok" }));
        }
        let deadline = handlers::deadline(method);
        let workspace = match self.workspace_path(Some(deadline)) {
            Ok(path) => path,
            Err(refusal) => return handlers::refused(method, refusal),
        };
        let mut git = handlers::git_for(self.host.as_mut(), &workspace, self.limits.timeout_read_ms, deadline);
        let answer = handlers::call(&mut git, &workspace, &self.limits, &mut self.handlers, method, params)?;
        // A mark kept: the Review pane and the screen both follow it, whichever of them marked.
        if method == review::MARK && answer["state"] == "ok" {
            out.event(review::MARKED, answer.clone());
        }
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
            finish::PLAN => finish::plan(&mut git, &workspace, &self.limits, params)?,
            finish::END => finish::end(&mut git, &workspace, &self.limits, params)?,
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
        let started = self.host.now();
        let answer = if call.name == show_tool::NAME {
            self.show_changes(call.arguments, call.meta)
        } else {
            self.run_tool(call.name, call.arguments, call.meta, out).map(|value| ToolResult::json(&value))
        };
        // `create_pull_request` has asked GitHub already, and attached its pill: no sweep after it.
        // Its one pill is not all of them: the next call still sweeps when one is due.
        if call.name != pull_request::NAME {
            self.tend_pills(started, TOOL_MS);
        }
        answer
    }

    fn handle(&mut self, method: &str, params: &Value, out: &mut Outbox) -> Result<Value, RpcError> {
        let started = self.host.now();
        let answer = if handlers::NAMES.contains(&method) {
            Ok(self.call_handler(method, params, out)?)
        } else if worktree::NAMES.contains(&method) || finish::NAMES.contains(&method) {
            self.call_worktree(method, params, out)
        } else {
            return Err(RpcError::no_method(method));
        };
        // Not after the editor's calls, whose time is short, nor after the panel's read, which
        // refreshed its own repository's pills, nor after End, which may have attached one: one
        // repository or one pill is not all of them, so the next call still sweeps when one is due.
        if !handlers::SLOTS.contains(&method) && method != pulls::NAME && method != finish::END {
            self.tend_pills(started, handlers::budget_ms(method));
        }
        answer
    }

    fn settings(&mut self, values: &Value, _out: &mut Outbox) {
        self.limits.apply(values);
    }
}
