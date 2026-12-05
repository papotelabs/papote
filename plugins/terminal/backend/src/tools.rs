//! The agents' tools (wiki: Terminal plugin, MCP tools; build step 20a): `list_profiles`,
//! `list_sessions`, `create_session` and `close`, each one request of the core's `terminal.*`
//! family with `"v": 1`. The core knows the caller from the tool call it serves (the conversation
//! and its working folder), applies the access rules and the approval gate of an agent's create;
//! the tools check their arguments, send them and pass the core's answer on. A refusal, the
//! tool's or the core's, is a result with `isError` whose text the model reads.
//!
//! **Custom profiles are the person's** (decided 2026-12-05): `list_profiles` gives the core's
//! detected profiles alone, never the store's ([`crate::custom`]), and `create_session` refuses a
//! `custom:` id here, so `custom` is never sent for an agent (the core refuses it too).
//!
//! `write`, `read` and `resize` are steps 21 and 22.

use crate::core::TERMINAL_API;
use crate::custom::ID_PREFIX;
use papote_plugin_sdk::Args;
use serde_json::{Map, Value, json};

/// Said by the tools that open or list sessions: what a terminal is for.
macro_rules! what_for {
    () => {
        "A terminal is for what does not end or needs input: a dev server, a watcher, a REPL, ssh, a debugger. A command that ends (a build, the tests, git, a listing) belongs in papote.run_trimmed, which compacts, caps and saves its output."
    };
}

/// One tool of the plugin.
pub struct Tool {
    /// Its bare name (the agent sees `terminal__<name>`).
    pub name: &'static str,
    /// The core request it sends.
    pub method: &'static str,
    description: &'static str,
    /// The JSON Schema `properties` of its input; also the arguments it accepts.
    properties: fn() -> Value,
    required: &'static [&'static str],
    /// Checks the values beyond their names; an `Err` is the model's to read.
    check: fn(&Args<'_>) -> Result<(), String>,
}

impl Tool {
    /// The entry of `tools/list`: a closed schema.
    pub fn listed(&self) -> Value {
        let mut schema = json!({ "type": "object", "properties": (self.properties)(), "additionalProperties": false });
        if !self.required.is_empty() {
            schema["required"] = json!(self.required);
        }
        json!({ "name": self.name, "description": self.description, "inputSchema": schema })
    }

    /// The core's params for `arguments`: refused before asking when an argument is unknown
    /// (`owner` included), missing or out of range; else the arguments given, plus `"v"`.
    pub fn params(&self, arguments: &Value) -> Result<Value, String> {
        let known = self.arguments();
        let known: Vec<&str> = known.iter().map(String::as_str).collect();
        let args = Args::new(arguments);
        args.only_for(&known, "this tool")?;
        for key in self.required {
            if args.get(key).is_none() {
                return Err(format!("{key} is required"));
            }
        }
        (self.check)(&args)?;
        let mut params = arguments.as_object().cloned().unwrap_or_else(Map::new);
        params.retain(|_, v| !v.is_null());
        params.insert("v".into(), json!(TERMINAL_API));
        Ok(Value::Object(params))
    }

    /// The arguments it accepts.
    pub fn arguments(&self) -> Vec<String> {
        match (self.properties)() {
            Value::Object(map) => map.keys().cloned().collect(),
            _ => Vec::new(),
        }
    }
}

/// The tool named `name`.
pub fn find(name: &str) -> Option<&'static Tool> {
    TOOLS.iter().find(|t| t.name == name)
}

/// `tools/list`'s `tools`.
pub fn listed() -> Value {
    Value::Array(TOOLS.iter().map(Tool::listed).collect())
}

/// The longest session name the core keeps.
pub const NAME_MAX: usize = 60;

/// Whether `profile` names one of the person's custom profiles.
pub fn is_custom(profile: &str) -> bool {
    profile.get(..ID_PREFIX.len()).is_some_and(|p| p.eq_ignore_ascii_case(ID_PREFIX))
}

/// What `create_session` answers a `custom:` profile.
pub fn custom_refused(profile: &str) -> String {
    format!(
        "{profile} is one of the person's custom profiles: only the person starts those, from the Terminal tab. Start a profile that list_profiles gives, or ask the person to open this one and share it with this conversation."
    )
}

pub const TOOLS: &[Tool] = &[
    Tool {
        name: "list_profiles",
        method: "terminal.list_profiles",
        description: concat!(
            "The shells a terminal session can start on this computer (PowerShell, Command Prompt, Git Bash, each WSL distribution, zsh…). ",
            "Answers { profiles: [ { id, name, icon, source, default } ], chosenMissing }: pass an id as create_session's profile; `default` marks the one a session gets when it names none, and chosenMissing says the person's chosen default no longer exists. ",
            "refresh: true detects them again (after installing a shell). The person's custom profiles are not listed: only the person starts those."
        ),
        properties: || json!({ "refresh": { "type": "boolean", "description": "Detect the shells again instead of using the cached list." } }),
        required: &[],
        check: |args| args.opt_bool("refresh").map(drop),
    },
    Tool {
        name: "list_sessions",
        method: "terminal.list_sessions",
        description: concat!(
            "The terminal sessions of this workspace this conversation may read, oldest first: { sessions: [ { session, name, profile, state, exitCode?, cwd, owner, share, held, access, busy, cols, rows, lastOutputAgoS } ] }. Never any output. ",
            "access is owner (this conversation opened it), readWrite, read or none; all: true lists the ones you may not read too. ",
            "The person's own sessions are not shared until they share one from the Terminal tab; held means the person has taken the session over. busy names the programs running in front of the shell, empty at its prompt."
        ),
        properties: || json!({ "all": { "type": "boolean", "description": "Also list the sessions this conversation may not read (access none)." } }),
        required: &[],
        check: |args| args.opt_bool("all").map(drop),
    },
    Tool {
        name: "create_session",
        method: "terminal.create",
        description: concat!(
            "Opens a terminal session of this conversation's: a shell running as the person, with their whole environment. Answers { session, name, profile, cwd, link }. ",
            what_for!(),
            " The session outlives your turn and shows in the person's Terminal tab: close it when it is no longer needed. Depending on the person's approval mode, they may be asked first.",
            " profile: an id from list_profiles (default: the default profile); a custom profile is refused. cwd: a folder inside the workspace's folder or this conversation's working folder, relative to the working folder (default: the working folder). name: at most 60 characters. cols and rows: the size (default 120 × 30)."
        ),
        properties: || {
            json!({
                "profile": { "type": "string", "description": "A profile id from list_profiles; default: the default profile." },
                "cwd": { "type": "string", "description": "The folder to start in, inside the workspace's folder or this conversation's working folder; a relative one is taken from the working folder." },
                "name": { "type": "string", "maxLength": NAME_MAX, "description": "The session's name in the Terminal tab; default: automatic." },
                "cols": { "type": "integer", "minimum": 20, "maximum": 400, "description": "Columns, default 120." },
                "rows": { "type": "integer", "minimum": 5, "maximum": 200, "description": "Rows, default 30." }
            })
        },
        required: &[],
        check: check_create,
    },
    Tool {
        name: "close",
        method: "terminal.close",
        description: concat!(
            "Ends a terminal session this conversation opened: hangs it up, then ends its programs after 3 s if they are still running; force: true ends them at once. Answers { ended: true, exitCode }. ",
            "Refused for a session the person or another conversation opened, even shared, and while the person has taken it over."
        ),
        properties: || {
            json!({
                "session": { "type": "string", "description": "The session's id, as create_session or list_sessions gave it (t_7)." },
                "force": { "type": "boolean", "description": "End the programs at once instead of hanging up first." }
            })
        },
        required: &["session"],
        check: |args| {
            if args.string("session")?.is_empty() {
                return Err("session must be a session id (t_7)".into());
            }
            args.opt_bool("force").map(drop)
        },
    },
];

/// `create_session`'s values: a profile that is not the person's, a name the core keeps whole,
/// a size in range.
fn check_create(args: &Args<'_>) -> Result<(), String> {
    if let Some(profile) = args.opt_string("profile")? {
        if profile.trim().is_empty() {
            return Err("profile must be a profile id from list_profiles, or left out for the default".into());
        }
        if is_custom(profile) {
            return Err(custom_refused(profile));
        }
    }
    args.opt_string("cwd")?;
    if args.opt_string("name")?.is_some_and(|n| n.chars().count() > NAME_MAX) {
        return Err(format!("name is at most {NAME_MAX} characters"));
    }
    args.opt_int("cols", 20..=400)?;
    args.opt_int("rows", 5..=200)?;
    Ok(())
}
