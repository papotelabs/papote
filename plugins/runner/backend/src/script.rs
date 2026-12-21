//! One script of `runner.json` (wiki: Runner plugin, Scripts): `name`, `command`, `cwd`, `env`
//! and `worktree` (an agent working in a folder of its own inside the workspace, a Git worktree,
//! runs it there: [`crate::worktree`]), checked strictly. The checks are the core's (`papote-runs` and `run.start`'s sizes) done
//! early, so a bad entry says why in the tab rather than at its start; the core checks them
//! again. An unknown field refuses the entry: a field this version does not read could change
//! what runs.

use crate::split::{join, split};
use serde_json::{Map, Value, json};
use std::collections::BTreeMap;

/// The longest name, in characters.
pub const MAX_NAME_CHARS: usize = 60;
/// The most bytes the program and its arguments may hold together (the core's).
pub const MAX_COMMAND_BYTES: usize = 30 * 1024;
/// The most arguments (the core's).
pub const MAX_ARGS: usize = 1_000;
/// The most `env` entries (the core's).
pub const MAX_ENV: usize = 200;
/// The longest `env` value, in bytes (the core's).
pub const MAX_ENV_VALUE_BYTES: usize = 32 * 1024;
/// The longest `cwd`, in bytes (the core's).
pub const MAX_CWD_BYTES: usize = 4 * 1024;

/// A script's command as the file writes it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Command {
    /// A line, split by [`split`].
    Line(String),
    /// `{ "program", "args" }`, taken whole.
    Parts { program: String, args: Vec<String> },
}

/// A checked script.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Script {
    pub name: String,
    pub command: Command,
    /// Relative to the workspace folder; `None` for the folder itself (an empty `cwd` too).
    pub cwd: Option<String>,
    pub env: BTreeMap<String, String>,
    /// An agent's start runs it in the agent's own working folder (`cwd` taken inside it), as a
    /// run of its own; the tab's and a start from the workspace folder run it as any script.
    pub worktree: bool,
    /// The program, then its arguments, as the core gets them.
    pub argv: Vec<String>,
}

impl Script {
    /// Reads and checks one entry of the file, or a script the tab sends.
    pub fn from_value(v: &Value) -> Result<Script, String> {
        let Some(o) = v.as_object() else { return Err("a script is an object { name, command, cwd?, env?, worktree? }".into()) };
        if let Some(k) = o.keys().find(|k| !["name", "command", "cwd", "env", "worktree"].contains(&k.as_str())) {
            return Err(format!("unknown field {k:?}: a script has name, command, cwd, env and worktree"));
        }
        let name = match o.get("name") {
            Some(Value::String(s)) => check_name(s)?,
            Some(_) => return Err("name must be text".into()),
            None => return Err("a script needs a name".into()),
        };
        let command = match o.get("command") {
            Some(Value::String(s)) => Command::Line(s.clone()),
            Some(Value::Object(parts)) => command_parts(parts)?,
            Some(_) => return Err("command must be text, or { program, args }".into()),
            None => return Err("a script needs a command".into()),
        };
        let argv = match &command {
            Command::Line(line) => split(line)?,
            Command::Parts { program, args } => std::iter::once(program.clone()).chain(args.iter().cloned()).collect(),
        };
        check_argv(&argv)?;
        let cwd = match o.get("cwd") {
            None | Some(Value::Null) => None,
            Some(Value::String(s)) => check_cwd(s)?,
            Some(_) => return Err("cwd must be text".into()),
        };
        let env = match o.get("env") {
            None | Some(Value::Null) => BTreeMap::new(),
            Some(Value::Object(m)) => check_env(m)?,
            Some(_) => return Err("env must be an object of NAME: value".into()),
        };
        let worktree = match o.get("worktree") {
            None | Some(Value::Null) => false,
            Some(Value::Bool(b)) => *b,
            Some(_) => return Err("worktree must be true or false".into()),
        };
        Ok(Script { name, command, cwd, env, worktree, argv })
    }

    /// The entry as the file writes it: `cwd` and `env` only when set, `worktree` only when true.
    pub fn to_value(&self) -> Value {
        let mut o = Map::new();
        o.insert("name".into(), json!(self.name));
        o.insert(
            "command".into(),
            match &self.command {
                Command::Line(line) => json!(line),
                Command::Parts { program, args } => json!({ "program": program, "args": args }),
            },
        );
        if let Some(cwd) = &self.cwd {
            o.insert("cwd".into(), json!(cwd));
        }
        if !self.env.is_empty() {
            o.insert("env".into(), json!(self.env));
        }
        if self.worktree {
            o.insert("worktree".into(), json!(true));
        }
        Value::Object(o)
    }

    /// The command as one line, to show: the line as written, or the parts joined (`None` when
    /// an argument holds a `"`, which only the parts can say).
    pub fn line(&self) -> Option<String> {
        match &self.command {
            Command::Line(line) => Some(line.trim().to_owned()),
            Command::Parts { .. } => join(&self.argv),
        }
    }

    /// The key names are compared by: the same name ignoring case.
    pub fn key(&self) -> String {
        key_of(&self.name)
    }
}

/// `name` folded for comparing: unique ignoring case.
pub fn key_of(name: &str) -> String {
    name.to_lowercase()
}

/// Whether `c` would not draw as itself in **Allow**: a control character (a tab and a line
/// break included), or a format character that reorders the text around it (bidi embeddings,
/// overrides and isolates), draws as nothing (zero-width spaces and joiners, the word joiner, a
/// soft hyphen, the byte-order mark, tag characters) or breaks the line (U+2028, U+2029).
fn is_hidden(c: char) -> bool {
    c.is_control()
        || matches!(
            c,
            '\u{A0}'
                | '\u{AD}'
                | '\u{34F}'
                | '\u{61C}'
                | '\u{115F}'
                | '\u{1160}'
                | '\u{1680}'
                | '\u{17B4}'
                | '\u{17B5}'
                | '\u{180B}'..='\u{180F}'
                | '\u{2000}'..='\u{200F}'
                | '\u{2028}'..='\u{202E}'
                | '\u{202F}'
                | '\u{205F}'..='\u{206F}'
                | '\u{2800}'
                | '\u{3000}'
                | '\u{3164}'
                | '\u{FEFF}'
                | '\u{FFA0}'
                | '\u{1D173}'..='\u{1D17A}'
                | '\u{FFF9}'..='\u{FFFB}'
                | '\u{E0000}'..='\u{E007F}'
        )
}

/// Refuses `s` when it holds a character [`is_hidden`] names: what the person allows must be
/// what they read (wiki: Runner plugin, Approval). `what` names the field in the refusal.
fn check_shown(what: &str, s: &str) -> Result<(), String> {
    match s.chars().find(|&c| is_hidden(c)) {
        Some(c) => Err(format!("{what} holds a control or invisible character (U+{:04X}), which Allow could not show as it is", c as u32)),
        None => Ok(()),
    }
}

fn check_name(s: &str) -> Result<String, String> {
    if s.trim().is_empty() {
        return Err("the name is empty".into());
    }
    if s.trim() != s {
        return Err("the name starts or ends with a space".into());
    }
    if s.chars().count() > MAX_NAME_CHARS {
        return Err(format!("the name is longer than {MAX_NAME_CHARS} characters"));
    }
    check_shown("the name", s)?;
    Ok(s.to_owned())
}

fn command_parts(parts: &Map<String, Value>) -> Result<Command, String> {
    if let Some(k) = parts.keys().find(|k| !["program", "args"].contains(&k.as_str())) {
        return Err(format!("unknown field {k:?} in command: it has program and args"));
    }
    let Some(Value::String(program)) = parts.get("program") else { return Err("command.program must be text".into()) };
    let args = match parts.get("args") {
        None | Some(Value::Null) => Vec::new(),
        Some(Value::Array(a)) => a.iter().map(|x| x.as_str().map(str::to_owned).ok_or("command.args must be a list of text")).collect::<Result<_, _>>()?,
        Some(_) => return Err("command.args must be a list of text".into()),
    };
    if program.trim().is_empty() {
        return Err("the command's program is empty".into());
    }
    Ok(Command::Parts { program: program.clone(), args })
}

fn check_argv(argv: &[String]) -> Result<(), String> {
    if argv.len() - 1 > MAX_ARGS {
        return Err(format!("a command has at most {MAX_ARGS} arguments"));
    }
    if argv.iter().map(String::len).sum::<usize>() > MAX_COMMAND_BYTES {
        return Err(format!("a command holds at most {} KiB", MAX_COMMAND_BYTES / 1024));
    }
    argv.iter().try_for_each(|a| check_shown("the command", a))
}

/// A folder relative to the workspace: no `..`, no root, no drive, no network path, no `:`
/// (a drive or a Windows stream). Empty, or only `.`, is the workspace itself.
pub fn check_cwd(s: &str) -> Result<Option<String>, String> {
    if s.len() > MAX_CWD_BYTES {
        return Err(format!("cwd holds at most {} KiB", MAX_CWD_BYTES / 1024));
    }
    check_shown("cwd", s)?;
    if s.trim().is_empty() {
        return Ok(None);
    }
    if s.starts_with(['/', '\\']) || s.contains(':') {
        return Err(format!("cwd {s:?} must be a folder relative to the workspace, not an absolute path"));
    }
    if s.split(['/', '\\']).any(|part| part == "..") {
        return Err(format!("cwd {s:?} must stay inside the workspace: no .."));
    }
    if s.split(['/', '\\']).all(|part| part.is_empty() || part == ".") {
        return Ok(None);
    }
    Ok(Some(s.to_owned()))
}

/// Additions to the person's environment: names `[A-Za-z_][A-Za-z0-9_]*`, none starting
/// `PAPOTE_` in any case, values text of at most 32 KiB with no control or invisible character
/// (each is drawn on a line of its own in **Allow**, so a line break would draw a variable more).
pub fn check_env(m: &Map<String, Value>) -> Result<BTreeMap<String, String>, String> {
    if m.len() > MAX_ENV {
        return Err(format!("a script adds at most {MAX_ENV} environment variables"));
    }
    let mut env = BTreeMap::new();
    for (name, value) in m {
        let mut chars = name.chars();
        let ok = chars.next().is_some_and(|c| c.is_ascii_alphabetic() || c == '_') && chars.all(|c| c.is_ascii_alphanumeric() || c == '_');
        if !ok {
            return Err(format!("the variable {name:?}: a name is letters, digits and _, not starting with a digit"));
        }
        if name.to_ascii_uppercase().starts_with("PAPOTE_") {
            return Err(format!("the variable {name}: names starting PAPOTE_ are Papote's own"));
        }
        let Some(value) = value.as_str() else { return Err(format!("the variable {name}: its value must be text")) };
        if value.len() > MAX_ENV_VALUE_BYTES {
            return Err(format!("the variable {name}: its value is longer than 32 KiB"));
        }
        check_shown(&format!("the variable {name}: its value"), value)?;
        env.insert(name.clone(), value.to_owned());
    }
    Ok(env)
}

#[cfg(test)]
#[path = "script_tests.rs"]
mod tests;
