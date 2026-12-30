//! `activity`: what a plugin reached, or tried to (wiki: Plugin sandbox › The runner: "a
//! notification `activity` with plugin, interface, target, outcome and bytes"). The runner
//! sends one for each network request, socket, program run, secret read and file open of the
//! component it holds; the core proxy reports each connection a plugin's program makes the same
//! way. File opens are folded together by the runner ([`Activity::count`]) so that a plugin
//! reading a whole tree does not flood the channel or the log.
//!
//! The core writes it to Activity ([`super::activity_log`], fed through
//! [`crate::view::EventSink::plugin_activity`]). A refusal the runner marks `notGranted`
//! raises the `permission-refused` card ([`super::refused`], [`super::refused_desk`]); a
//! missing program raises a notice ([`super::missing_program`]); uses are counted from the log
//! ([`super::usage`]).
//!
//! The runner is trusted; the component is not, so the runner never relays an `activity` the
//! component sends through `host.notify` ([`ACTIVITY`] is reserved), and the host sets
//! `workspace` and `plugin` from the process it read the line from, never from the line.

use super::activity_model::ModelPurpose;
use super::names::{GrantOwner, PluginId};
use crate::ids::WorkspaceSlug;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use ts_rs::TS;

/// The notification the runner sends the core for each use.
pub const ACTIVITY: &str = "activity";

/// The `reason` of the report a runner sends when a program it runs has started; its end is
/// reported with another reason (`exit 0`, `timed out…`). The plugin host counts the programs
/// running from these two (idle stop), and usage counts a run by its start.
pub const PROCESS_STARTED: &str = "started";

/// Longest `target` or `reason` kept, in characters; the rest is cut.
pub const MAX_ACTIVITY_TEXT: usize = 1_000;

/// One use of a host interface by a plugin.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct Activity {
    /// The workspace whose runner (or program) it was.
    pub workspace: WorkspaceSlug,
    /// The plugin, or `papote` for the core's own command tool (`papote.run_trimmed`).
    pub plugin: GrantOwner,
    /// Which interface served it.
    pub interface: ActivityInterface,
    /// What was reached: `https://host:443/path` without its query, `host:port`, a program's
    /// granted name, a secret's id, a file's **host** path (the runner maps the component's
    /// `/workspace/…` back; for a summary of folded opens, the granted folder). Never a
    /// secret's value, never an argument (arguments may hold anything).
    pub target: String,
    /// Whether it went through.
    pub outcome: ActivityOutcome,
    /// Bytes moved (sent and received together), when known; 0 otherwise.
    #[serde(default)]
    #[ts(type = "number")]
    pub bytes: u64,
    /// Why it was refused or failed, for the log and the card.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub reason: Option<String>,
    /// For a file use only: whether it read or wrote.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub access: Option<FileAccess>,
    /// How many uses this report stands for: 1, or more when the runner folded several file
    /// uses of one granted folder into one report (then `target` is that folder). Never 0.
    #[serde(default = "one")]
    #[ts(type = "number")]
    pub count: u64,
    /// For a refusal: the target is outside the grant, so a grant would cure it (a host, a
    /// socket address, a program or an own secret not granted, a write in a folder granted
    /// read-only). Such a refusal raises the `permission-refused` card
    /// ([`super::refused::Refusal::of`]); any other (an internal address, a bad `cwd`, another
    /// plugin's secret, a folded summary) is only logged. Set by the runner; `false` when
    /// absent.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    #[ts(as = "Option<bool>", optional)]
    pub not_granted: bool,
    /// The runner was serving a `tools/call` when it happened, so it belongs to the turn that
    /// made the call; `false` for a handler, a status item or a view's call (outside any turn),
    /// and for folded file uses. Set by the runner; `false` when absent.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    #[ts(as = "Option<bool>", optional)]
    pub in_tool_call: bool,
    /// For a model request only ([`ActivityInterface::Model`], [`super::activity_model`]): the
    /// provider's id (`anthropic`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub provider: Option<String>,
    /// For a model request: the model id at that provider (also the `target`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub model: Option<String>,
    /// For a model request: input tokens billed at the base rate.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(type = "number", optional)]
    pub input_tokens: Option<u64>,
    /// For a model request: output tokens.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(type = "number", optional)]
    pub output_tokens: Option<u64>,
    /// For a model request: input tokens read from the prompt cache.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(type = "number", optional)]
    pub cache_read_tokens: Option<u64>,
    /// For a model request: input tokens written to the prompt cache.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(type = "number", optional)]
    pub cache_write_tokens: Option<u64>,
    /// For a model request: its cost in millionths of a US dollar, at the provider's prices.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(type = "number", optional)]
    pub cost_micros: Option<u64>,
    /// For a model request: the conversation it was made for.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub conversation: Option<String>,
    /// For a model request: what it was for.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub purpose: Option<ModelPurpose>,
    /// For the core's own records of agents, the person and plugins' events (interfaces `tool`,
    /// `request`, `user`, `event`): a stable, dotted, machine-matchable name (`tool.call`,
    /// `request.ask`, `user.answer`, `git.pull-request.merged`), matched by prefix.
    /// [`super::activity_kinds`], [`super::activity_event`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub kind: Option<String>,
    /// For a plugin's event: its short summary, for the person.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub summary: Option<String>,
    /// Small structured facts about the entry, for whoever matches on its `kind` (never a
    /// secret, an argument or a result). At most [`super::activity_event::MAX_EVENT_DATA`]
    /// bytes once written.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(type = "unknown", optional)]
    pub data: Option<Value>,
}

fn one() -> u64 {
    1
}

/// What a file use did. Opening for writing, creating, truncating, and making, renaming or
/// removing an entry are writes; everything else is a read.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum FileAccess {
    /// Opened to read, or a folder opened to list.
    Read,
    /// Opened to write, created, truncated, or an entry made, renamed or removed.
    Write,
}

/// The host interface of a use.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum ActivityInterface {
    /// An outgoing `wasi:http` request (each redirect is a request of its own).
    Http,
    /// A `wasi:sockets` TCP connection.
    Sockets,
    /// A program run (`papote:plugin/process`).
    Process,
    /// A secret read or resolved (`papote:plugin/secrets`, a `secret:` reference).
    Secrets,
    /// A connection a plugin's program made through the core proxy.
    Proxy,
    /// A file or folder opened, made, renamed or removed (`wasi:filesystem`), or refused.
    Filesystem,
    /// Not a use: the person changed the plugin's grant ([`super::grant_log`]). `target` is the
    /// entry, `reason` the grant field it is in.
    Grant,
    /// A call of an MCP link's tool (an outside server): `target` is the dotted tool name,
    /// `reason` holds the call's duration and its error, if any.
    Mcp,
    /// Not a use of the machine: a plugin changed the tags of the conversation it served
    /// (`conversation.tags.set`, [`super::conversation_tags`]). `target` is the conversation's
    /// id, `reason` what was added and removed, or why it was refused.
    Conversation,
    /// Not a use of the machine: a plugin asked the person for a go-ahead (`confirm.ask`,
    /// [`super::confirm_ask`]), and what they answered. `target` is what it acts on (its
    /// `target`, else its `action`), `reason` the action and the decision; never the details.
    Confirm,
    /// Not a use of the machine: a plugin told the person something (`notify`, from its
    /// backend or a view, [`super::plugin_asks`]). `target` is the title, `reason` why it was
    /// refused or dropped.
    Notify,
    /// Not a use of the machine by itself: a plugin's `automation.*` request
    /// ([`crate::automation`]). `target` is the method, `reason` what it changed (how many
    /// automations kept and refused, the key stopped) or why it was refused. Also a tool call
    /// an unattended run was refused because the approval level would have asked the person:
    /// `target` is the tool (`git.push`), `reason` says so.
    Automation,
    /// Not a use of the machine by a plugin: one request to a model (a step of a turn, or a
    /// side call), logged by the core under `papote` for usage and cost
    /// ([`super::activity_model`]). `target` is the model id, `reason` why it failed.
    Model,
    /// Not a use of the machine: an agent called a tool (Papote's or a plugin's), logged by the
    /// core ([`super::activity_kinds`]). `target` is the dotted tool name, `kind` `tool.call`,
    /// `reason` why it was refused or failed; never the arguments or the result.
    Tool,
    /// Not a use of the machine: an agent asked the person for something (a card) or called
    /// another agent. `kind` is `request.<what>`, `target` the tool or the agent called.
    Request,
    /// Not a use of the machine: something the person did (answered a card, sent a message,
    /// stopped a turn, closed or reopened a conversation, changed a setting). `kind` is
    /// `user.<what>`.
    User,
    /// Not a use of the machine: an event a plugin reports about its own world (a pull request
    /// merged), through the SDK's `event` call ([`super::activity_event`]). The `kind` always
    /// starts with the plugin's id; the plugin never writes any other interface.
    Event,
}

impl ActivityInterface {
    /// The interfaces only the core writes, never a runner's report: a sandbox use cannot be
    /// confused with these, and a plugin cannot forge one.
    pub fn is_core_record(self) -> bool {
        matches!(self, Self::Tool | Self::Request | Self::User | Self::Event)
    }
}

/// How a use ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum ActivityOutcome {
    /// Granted and done.
    Allowed,
    /// Not granted: the card's case.
    Refused,
    /// Granted, but it could not be done (a host that does not answer, a missing program).
    Failed,
    /// A grant entry taken back (`plugin.revoke`); with interface `grant` only. An **Always
    /// allow** is `allowed` with that interface.
    Revoked,
}

impl Activity {
    /// Reads the params of an `activity` notification from the runner of `plugin` in
    /// `workspace`: those two come from the process, whatever the params say. Texts are cut
    /// to [`MAX_ACTIVITY_TEXT`].
    pub fn from_runner(
        workspace: &WorkspaceSlug,
        plugin: &PluginId,
        params: Value,
    ) -> Result<Self, String> {
        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct Params {
            interface: ActivityInterface,
            target: String,
            outcome: ActivityOutcome,
            #[serde(default)]
            bytes: u64,
            #[serde(default)]
            reason: Option<String>,
            #[serde(default)]
            access: Option<FileAccess>,
            #[serde(default = "one")]
            count: u64,
            #[serde(default)]
            not_granted: bool,
            #[serde(default)]
            in_tool_call: bool,
        }
        let p: Params = serde_json::from_value(params).map_err(|e| e.to_string())?;
        if p.interface.is_core_record() {
            return Err("that interface is written by the core alone".to_owned());
        }
        // A runner reports no model request: those fields stay absent.
        let mut activity = Self::one(
            workspace.clone(),
            plugin,
            p.interface,
            p.target,
            p.outcome,
            p.bytes,
            p.reason,
        );
        activity.access = p.access;
        activity.count = p.count.max(1);
        activity.not_granted = p.not_granted;
        activity.in_tool_call = p.in_tool_call;
        Ok(activity)
    }

    /// One use of `interface`, not a file's: no `access`, a `count` of 1. `target` and `reason`
    /// are cut to [`MAX_ACTIVITY_TEXT`], as a runner's are.
    pub fn one(
        workspace: WorkspaceSlug,
        plugin: impl Into<GrantOwner>,
        interface: ActivityInterface,
        target: String,
        outcome: ActivityOutcome,
        bytes: u64,
        reason: Option<String>,
    ) -> Self {
        Self {
            workspace,
            plugin: plugin.into(),
            interface,
            target: cut(target),
            outcome,
            bytes,
            reason: reason.map(cut),
            access: None,
            count: 1,
            not_granted: false,
            in_tool_call: false,
            provider: None,
            model: None,
            input_tokens: None,
            output_tokens: None,
            cache_read_tokens: None,
            cache_write_tokens: None,
            cost_micros: None,
            conversation: None,
            purpose: None,
            kind: None,
            summary: None,
            data: None,
        }
    }

    /// The params the runner sends: the activity without `workspace` and `plugin`.
    pub fn runner_params(&self) -> Value {
        let mut value = serde_json::to_value(self).unwrap_or(Value::Null);
        if let Some(object) = value.as_object_mut() {
            object.remove("workspace");
            object.remove("plugin");
        }
        value
    }
}

impl std::fmt::Display for Activity {
    /// One log line: `plugin p in ws: http https://host/x allowed (120 bytes)`.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let interface = serde_json::to_value(self.interface).unwrap_or(Value::Null);
        let outcome = serde_json::to_value(self.outcome).unwrap_or(Value::Null);
        write!(
            f,
            "plugin {} in {}: {} {}",
            self.plugin,
            self.workspace,
            interface.as_str().unwrap_or("?"),
            self.target,
        )?;
        match self.access {
            Some(FileAccess::Read) => f.write_str(" read")?,
            Some(FileAccess::Write) => f.write_str(" write")?,
            None => {}
        }
        write!(f, " {}", outcome.as_str().unwrap_or("?"))?;
        if self.count > 1 {
            write!(f, " ({} times)", self.count)?;
        }
        if self.bytes > 0 {
            write!(f, " ({} bytes)", self.bytes)?;
        }
        if let Some(reason) = &self.reason {
            write!(f, ": {reason}")?;
        }
        Ok(())
    }
}

/// `text` cut to [`MAX_ACTIVITY_TEXT`] characters.
pub(super) fn cut(text: String) -> String {
    match text.char_indices().nth(MAX_ACTIVITY_TEXT) {
        Some((at, _)) => text[..at].to_owned(),
        None => text,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn the_process_names_the_plugin_not_the_line() -> Result<(), String> {
        let ws = WorkspaceSlug::parse("main").map_err(|e| e.to_string())?;
        let plugin = PluginId::parse("git").map_err(|e| e.to_string())?;
        let params = json!({
            "workspace": "other", "plugin": "evil",
            "interface": "http", "target": "https://example.org:443/x",
            "outcome": "refused", "reason": "not granted", "bytes": 0
        });
        let a = Activity::from_runner(&ws, &plugin, params)?;
        assert_eq!(a.plugin, plugin);
        assert_eq!(a.workspace, ws);
        assert_eq!(a.outcome, ActivityOutcome::Refused);
        assert_eq!(
            a.to_string(),
            "plugin git in main: http https://example.org:443/x refused: not granted"
        );
        // The runner's params round-trip.
        let again = Activity::from_runner(&ws, &plugin, a.runner_params())?;
        assert_eq!(again, a);
        assert!(!a.not_granted && !a.in_tool_call, "false when absent");
        let marked = json!({
            "interface": "process", "target": "docker", "outcome": "refused",
            "notGranted": true, "inToolCall": true
        });
        let m = Activity::from_runner(&ws, &plugin, marked)?;
        assert!(m.not_granted && m.in_tool_call);
        assert_eq!(Activity::from_runner(&ws, &plugin, m.runner_params())?, m);
        Ok(())
    }

    #[test]
    fn a_file_use_carries_its_access_and_count() -> Result<(), String> {
        let ws = WorkspaceSlug::parse("main").map_err(|e| e.to_string())?;
        let plugin = PluginId::parse("git").map_err(|e| e.to_string())?;
        let params = json!({
            "interface": "filesystem", "target": "C:\\proj", "outcome": "allowed",
            "access": "read", "count": 12
        });
        let a = Activity::from_runner(&ws, &plugin, params)?;
        assert_eq!(a.interface, ActivityInterface::Filesystem);
        assert_eq!(a.access, Some(FileAccess::Read));
        assert_eq!(a.count, 12);
        assert_eq!(
            a.to_string(),
            "plugin git in main: filesystem C:\\proj read allowed (12 times)"
        );
        assert_eq!(Activity::from_runner(&ws, &plugin, a.runner_params())?, a);
        // An older runner's line: no access, a count of 1; a count of 0 reads as 1.
        let plain = json!({ "interface": "http", "target": "x", "outcome": "allowed" });
        let p = Activity::from_runner(&ws, &plugin, plain)?;
        assert_eq!((p.access, p.count), (None, 1));
        let zero = json!({ "interface": "http", "target": "x", "outcome": "allowed", "count": 0 });
        assert_eq!(Activity::from_runner(&ws, &plugin, zero)?.count, 1);
        Ok(())
    }

    #[test]
    fn long_texts_are_cut_and_bad_params_refused() -> Result<(), String> {
        let ws = WorkspaceSlug::parse("main").map_err(|e| e.to_string())?;
        let plugin = PluginId::parse("git").map_err(|e| e.to_string())?;
        let long = "é".repeat(MAX_ACTIVITY_TEXT + 5);
        let params = json!({ "interface": "process", "target": long, "outcome": "allowed" });
        let a = Activity::from_runner(&ws, &plugin, params)?;
        assert_eq!(a.target.chars().count(), MAX_ACTIVITY_TEXT);
        // The same bound for an activity the core builds itself (proxy, grant changes).
        let one = Activity::one(
            ws.clone(),
            plugin.clone(),
            ActivityInterface::Http,
            long.clone(),
            ActivityOutcome::Refused,
            0,
            Some(long),
        );
        assert_eq!(one.target.chars().count(), MAX_ACTIVITY_TEXT);
        assert_eq!(
            one.reason.map(|r| r.chars().count()),
            Some(MAX_ACTIVITY_TEXT)
        );
        let bad = json!({ "interface": "telepathy", "target": "x", "outcome": "allowed" });
        assert!(Activity::from_runner(&ws, &plugin, bad).is_err());
        Ok(())
    }
}
