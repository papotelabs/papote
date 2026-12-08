//! `terminal.create`'s `custom` param (wiki: Terminal plugin, Profiles; The person's control):
//! a program line the person wrote in the Terminal tab, which the plugin keeps in its `${data}`
//! and hands over at each creation. The core keeps no custom profile; it checks the one it is
//! given and starts it.
//!
//! - **The person's only.** A custom profile is a program line run as the person, so only a
//!   view acting for the person may start one; an agent's tool call is refused (`-32001`)
//!   before any field is looked at, so an agent learns nothing of the machine's programs from
//!   the answer. No approval gate is involved: the person's creation never asks.
//! - **Every field is checked** before anything starts, each bad one `-32602`: the id
//!   (`custom:…`), the names, the program (an absolute path or a name on `PATH`, found as the
//!   detected shells are), the arguments and the environment (no `PAPOTE_*` name: the core's
//!   own, `PAPOTE_TERMINAL_SESSION` among them, are not the profile's to change).

use papote_terminal::profiles::{Profile, ProfileId, ProfileSource};
use papote_terminal::session::Caller;
use serde::Deserialize;
use std::collections::BTreeMap;

use crate::requests_terminal::Ctx;
use crate::rpc_codes::INVALID_PARAMS;

/// What every custom profile's id starts with, so it never meets a detected one's.
const ID_PREFIX: &str = "custom:";
/// The longest id, in characters.
const ID_MAX: usize = 80;
/// The longest profile name, in characters.
const NAME_MAX: usize = 60;
/// The most arguments.
const ARGS_MAX: usize = 64;
/// The longest argument, in bytes.
const ARG_MAX_BYTES: usize = 4 * 1024;
/// The most environment entries.
const ENV_MAX: usize = 64;
/// The longest environment value, in bytes.
const ENV_VALUE_MAX_BYTES: usize = 32 * 1024;
/// The longest icon name, in characters.
const ICON_MAX: usize = 40;
/// The icon of a custom profile that names none.
const DEFAULT_ICON: &str = "terminal";

/// `custom: { id, name, program, args?, env?, icon? }`, as the plugin sends it.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct CustomProfile {
    /// `custom:` then `[A-Za-z0-9_.:-]`, at most [`ID_MAX`]: the session's `profile`.
    id: String,
    /// The profile's name, not blank, at most [`NAME_MAX`].
    name: String,
    /// An absolute path, or a name looked up on `PATH`.
    program: String,
    #[serde(default)]
    args: Vec<String>,
    /// Added to the session's environment last, as a detected profile's own `env` is.
    #[serde(default)]
    env: BTreeMap<String, String>,
    /// A Lucide name; [`DEFAULT_ICON`] when absent.
    icon: Option<String>,
}

/// The profile the person's `custom` param starts, once its caller and every field are
/// checked and its program is found.
pub(crate) async fn profile(
    ctx: &Ctx<'_>,
    custom: CustomProfile,
) -> Result<Profile, (i64, String)> {
    if matches!(ctx.asker.caller, Caller::Agent { .. }) {
        return Err(ctx.refused("only the person starts a custom profile, from the Terminal tab"));
    }
    let invalid = |why: String| (INVALID_PARAMS, format!("{}: custom.{why}", ctx.method));
    check(&custom).map_err(invalid)?;
    let Some(program) = ctx.terminals.find_program(&custom.program).await else {
        return Err(invalid(format!(
            "program: {:?} was not found: give an absolute path to a program, or the name of \
             one on PATH",
            custom.program
        )));
    };
    let mut argv = vec![program.display().to_string()];
    argv.extend(custom.args);
    Ok(Profile {
        id: ProfileId::new(custom.id),
        name: custom.name,
        icon: custom.icon.unwrap_or_else(|| DEFAULT_ICON.to_owned()),
        argv,
        env: custom.env,
        source: ProfileSource::Custom,
    })
}

/// Every field's rule but the program's lookup; the error names the field (`id: …`).
fn check(c: &CustomProfile) -> Result<(), String> {
    let id_char = |ch: char| ch.is_ascii_alphanumeric() || "_.:-".contains(ch);
    if !c.id.starts_with(ID_PREFIX)
        || c.id.len() == ID_PREFIX.len()
        || c.id.chars().count() > ID_MAX
        || !c.id.chars().all(id_char)
    {
        return Err(format!(
            "id: {:?} must be \"{ID_PREFIX}\" then letters, digits, _ . : or -, at most \
             {ID_MAX} characters",
            c.id
        ));
    }
    if c.name.trim().is_empty() || c.name.chars().count() > NAME_MAX {
        return Err(format!(
            "name: must not be blank and at most {NAME_MAX} characters"
        ));
    }
    if c.program.is_empty() || c.program.contains('\0') {
        return Err("program: must not be empty nor hold a NUL".to_owned());
    }
    if c.args.len() > ARGS_MAX {
        return Err(format!("args: at most {ARGS_MAX} arguments"));
    }
    if let Some(i) = c
        .args
        .iter()
        .position(|a| a.len() > ARG_MAX_BYTES || a.contains('\0'))
    {
        return Err(format!(
            "args[{i}]: at most {} KiB and no NUL",
            ARG_MAX_BYTES / 1024
        ));
    }
    if c.env.len() > ENV_MAX {
        return Err(format!("env: at most {ENV_MAX} entries"));
    }
    for (name, value) in &c.env {
        check_env(name, value)?;
    }
    match &c.icon {
        Some(icon) => check_icon(icon),
        None => Ok(()),
    }
}

/// An icon name: a Lucide name, `a-z`, `0-9` and `-`, at most [`ICON_MAX`] characters.
fn check_icon(icon: &str) -> Result<(), String> {
    let lucide = |ch: char| ch.is_ascii_lowercase() || ch.is_ascii_digit() || ch == '-';
    if icon.is_empty() || icon.len() > ICON_MAX || !icon.chars().all(lucide) {
        return Err(format!(
            "icon: {icon:?} must be a Lucide name (a-z, 0-9, -), at most {ICON_MAX} \
             characters"
        ));
    }
    Ok(())
}

/// One environment entry: a portable name not starting with `PAPOTE_` (in any case, as
/// Windows' names ignore it), a value at most [`ENV_VALUE_MAX_BYTES`] without NUL.
fn check_env(name: &str, value: &str) -> Result<(), String> {
    let mut chars = name.chars();
    let portable = chars
        .next()
        .is_some_and(|first| first.is_ascii_alphabetic() || first == '_')
        && chars.all(|ch| ch.is_ascii_alphanumeric() || ch == '_');
    if !portable {
        return Err(format!(
            "env: {name:?} is not a variable name ([A-Za-z_][A-Za-z0-9_]*)"
        ));
    }
    if name
        .get(..7)
        .is_some_and(|prefix| prefix.eq_ignore_ascii_case("PAPOTE_"))
    {
        return Err(format!(
            "env: {name:?}: names starting with PAPOTE_ are the core's"
        ));
    }
    if value.len() > ENV_VALUE_MAX_BYTES || value.contains('\0') {
        return Err(format!(
            "env.{name}: at most {} KiB and no NUL",
            ENV_VALUE_MAX_BYTES / 1024
        ));
    }
    Ok(())
}
