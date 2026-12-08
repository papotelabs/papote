//! The environment a session's shell starts with (wiki: Terminal plugin, Profiles, "The
//! session's environment").

use super::Profile;
use papote_core::ids::TerminalSessionId;
use std::ffi::{OsStr, OsString};

/// The names the core sets on every session, after the inherited ones.
const TERMINAL_VARS: [(&str, &str); 3] = [
    ("TERM", "xterm-256color"),
    ("COLORTERM", "truecolor"),
    ("TERM_PROGRAM", "Papote"),
];

/// The session's whole environment, to start the shell with a cleared environment plus these.
///
/// It is the server's own (`inherited`, from `std::env::vars_os()`), which is the person's: a
/// terminal without their `PATH` is useless. Every inherited `PAPOTE_*` name is removed, as
/// the host sets some for plugin processes and none belongs in a shell; no proxy variable is
/// added. Then `TERM=xterm-256color`, `COLORTERM=truecolor`, `TERM_PROGRAM=Papote` and
/// `PAPOTE_TERMINAL_SESSION=<session>`; the profile's own `env` last, over all of these but
/// its `PAPOTE_*` names, which are dropped too: a custom profile may not set the session's id
/// or any other of Papote's names. The host refuses such a profile; this holds whatever
/// reaches it.
///
/// Names compare without case when `windows`, as Windows' do: a profile's `Path` replaces the
/// inherited `PATH` rather than adding a second one.
pub fn session_env(
    inherited: impl IntoIterator<Item = (OsString, OsString)>,
    session: &TerminalSessionId,
    profile: &Profile,
    windows: bool,
) -> Vec<(OsString, OsString)> {
    let mut vars: Vec<(OsString, OsString)> = inherited
        .into_iter()
        .filter(|(name, _)| !is_papote_name(name, windows))
        .collect();
    let ours = TERMINAL_VARS
        .iter()
        .map(|&(k, v)| (k.to_owned(), v.to_owned()))
        .chain([("PAPOTE_TERMINAL_SESSION".to_owned(), session.to_string())])
        .chain(
            profile
                .env
                .iter()
                .filter(|(name, _)| !is_papote_name(OsStr::new(name), windows))
                .map(|(k, v)| (k.clone(), v.clone())),
        );
    for (name, value) in ours {
        set(&mut vars, name.into(), value.into(), windows);
    }
    vars
}

/// The `PAPOTE_` prefix; in any case on Windows, whose names ignore case.
fn is_papote_name(name: &OsStr, windows: bool) -> bool {
    name.to_str().is_some_and(|n| {
        n.get(..7).is_some_and(|prefix| {
            prefix == "PAPOTE_" || (windows && prefix.eq_ignore_ascii_case("PAPOTE_"))
        })
    })
}

fn set(vars: &mut Vec<(OsString, OsString)>, name: OsString, value: OsString, windows: bool) {
    let same = |other: &OsString| {
        if windows {
            other.eq_ignore_ascii_case(&name)
        } else {
            *other == name
        }
    };
    match vars.iter_mut().find(|(other, _)| same(other)) {
        Some(slot) => slot.1 = value,
        None => vars.push((name, value)),
    }
}
