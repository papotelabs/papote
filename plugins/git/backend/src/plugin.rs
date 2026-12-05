//! The plugin's part of the protocol (wiki: Plugin runtime › Protocol), on `papote-plugin-sdk`'s
//! [`Plugin`]: the five read-only tools, and the Git tab's handlers (`handlers.rs`), whose
//! notices go out as `view.event` through the SDK's [`Outbox`].

use papote_plugin_sdk::{Outbox, Plugin, RpcError, ToolCall, ToolResult};
use serde_json::Value;

use crate::git::{Git, Refusal, open_repo, working_folder, workspace_host_path};
use crate::handlers::{self, State};
use crate::host::Host;
use crate::limits::Limits;
use crate::tools;

/// The key the core sets on a tool call to the conversation's working folder (wiki: Core slot
/// handlers › How the path reaches tools; proposed, not set by the core yet).
pub const WORKING_FOLDER: &str = "papote/workingFolder";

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

    fn run_tool(&mut self, name: &str, arguments: &Value, meta: Option<&str>) -> Result<Value, String> {
        tools::check(name, arguments)?;
        let timeout = self.limits.timeout_read_ms;
        let workspace = self.workspace_path(None)?;
        let (cwd, top) = working_folder(&workspace, meta);
        let mut safe = vec![workspace.clone()];
        if top != workspace {
            safe.push(top.clone());
        }
        let mut git = Git::new(self.host.as_mut(), &cwd, safe, timeout);
        let repo = open_repo(&mut git, &workspace, &top)?;
        tools::call(&mut git, &repo, &self.limits, name, arguments)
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
            && let Some(data) = handlers::notice(&mut self.handlers, &answer)
        {
            out.event("changes", data);
        }
        // A write that worked moved HEAD or the remote branches: the views read again.
        if handlers::WRITES.contains(&method) && answer["ok"] == serde_json::json!(true) {
            out.event("branch", serde_json::json!({ "method": method, "branch": answer["list"]["branch"], "head": answer["list"]["head"] }));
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
    fn call_tool(&mut self, call: ToolCall<'_>, _out: &mut Outbox) -> Result<ToolResult, String> {
        let working = call.meta[WORKING_FOLDER].as_str();
        self.run_tool(call.name, call.arguments, working).map(|value| ToolResult::json(&value))
    }

    fn handle(&mut self, method: &str, params: &Value, out: &mut Outbox) -> Result<Value, RpcError> {
        if handlers::NAMES.contains(&method) { Ok(self.call_handler(method, params, out)?) } else { Err(RpcError::no_method(method)) }
    }

    fn settings(&mut self, values: &Value, _out: &mut Outbox) {
        self.limits.apply(values);
    }
}
