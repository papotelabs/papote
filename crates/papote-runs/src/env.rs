//! The environment a run starts with (wiki: Runner plugin, Runs, "Environment").

use crate::RunError;
use papote_core::ids::ScriptRunId;
use std::ffi::{OsStr, OsString};

/// The longest value of a script's `env`, in bytes.
pub const MAX_ENV_VALUE_BYTES: usize = 32 * 1024;

/// The proxy variables removed from the inherited environment, in any case: a run is outside
/// Papote's proxy, and a proxy set for the server is not the person's.
const PROXY_VARS: [&str; 4] = ["HTTP_PROXY", "HTTPS_PROXY", "ALL_PROXY", "NO_PROXY"];

/// What the core sets on every run, before the script's own `env`: a pipe turns colour off
/// in most tools, and the log widget reads ANSI colours.
const COLOUR_VARS: [(&str, &str); 2] = [("FORCE_COLOR", "1"), ("CLICOLOR_FORCE", "1")];

/// Refuses a script `env` entry the wiki does not allow: a name not `[A-Za-z_][A-Za-z0-9_]*`,
/// one starting `PAPOTE_` in any case (the core's own), or a value over
/// [`MAX_ENV_VALUE_BYTES`] or holding a NUL (no OS can pass it).
pub fn check_env_entry(name: &str, value: &str) -> Result<(), RunError> {
    let bad = |reason: &'static str| RunError::BadEnv {
        name: name.to_owned(),
        reason,
    };
    let mut chars = name.chars();
    let first_ok = chars
        .next()
        .is_some_and(|c| c.is_ascii_alphabetic() || c == '_');
    if !first_ok || !chars.all(|c| c.is_ascii_alphanumeric() || c == '_') {
        return Err(bad(
            "a name is letters, digits and _, not starting with a digit",
        ));
    }
    if is_papote_name(OsStr::new(name)) {
        return Err(bad("names starting PAPOTE_ are Papote's own"));
    }
    if value.len() > MAX_ENV_VALUE_BYTES {
        return Err(bad("its value is longer than 32 KiB"));
    }
    if value.contains('\0') {
        return Err(bad("its value holds a NUL character"));
    }
    Ok(())
}

/// The run's whole environment, to start it with a cleared environment plus these.
///
/// The server's own (`inherited`, from `std::env::vars_os()`), which is the person's, less
/// every `PAPOTE_*` and proxy variable; then `FORCE_COLOR=1`, `CLICOLOR_FORCE=1` and
/// `PAPOTE_RUN=<id>`; then the script's `env` (checked by [`check_env_entry`]), over all of
/// these. Names compare without case when `windows`, as Windows' do: a script's `Path`
/// replaces the inherited `PATH` rather than adding a second one.
pub fn run_env(
    inherited: impl IntoIterator<Item = (OsString, OsString)>,
    run: &ScriptRunId,
    script_env: &[(String, String)],
    windows: bool,
) -> Result<Vec<(OsString, OsString)>, RunError> {
    for (name, value) in script_env {
        check_env_entry(name, value)?;
    }
    let mut vars: Vec<(OsString, OsString)> = inherited
        .into_iter()
        .filter(|(name, _)| !is_papote_name(name) && !is_proxy_name(name))
        .collect();
    let ours = COLOUR_VARS
        .iter()
        .map(|&(k, v)| (k.to_owned(), v.to_owned()))
        .chain([("PAPOTE_RUN".to_owned(), run.to_string())])
        .chain(script_env.iter().cloned());
    for (name, value) in ours {
        set(&mut vars, name.into(), value.into(), windows);
    }
    Ok(vars)
}

/// The value of `name` in `vars`, compared without case when `windows`.
pub(crate) fn get<'a>(
    vars: &'a [(OsString, OsString)],
    name: &str,
    windows: bool,
) -> Option<&'a OsStr> {
    vars.iter()
        .find(|(k, _)| same_name(k, OsStr::new(name), windows))
        .map(|(_, v)| v.as_os_str())
}

/// The `PAPOTE_` prefix, in any case: on Unix a `papote_x` is not the core's, but it is no
/// name a project needs either, and one rule is simpler to say.
fn is_papote_name(name: &OsStr) -> bool {
    name.to_str().is_some_and(|n| {
        n.get(..7)
            .is_some_and(|p| p.eq_ignore_ascii_case("PAPOTE_"))
    })
}

fn is_proxy_name(name: &OsStr) -> bool {
    name.to_str()
        .is_some_and(|n| PROXY_VARS.iter().any(|p| p.eq_ignore_ascii_case(n)))
}

fn same_name(a: &OsStr, b: &OsStr, windows: bool) -> bool {
    if windows {
        a.eq_ignore_ascii_case(b)
    } else {
        a == b
    }
}

fn set(vars: &mut Vec<(OsString, OsString)>, name: OsString, value: OsString, windows: bool) {
    match vars
        .iter_mut()
        .find(|(other, _)| same_name(other, &name, windows))
    {
        Some(slot) => slot.1 = value,
        None => vars.push((name, value)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn os(pairs: &[(&str, &str)]) -> Vec<(OsString, OsString)> {
        pairs.iter().map(|&(k, v)| (k.into(), v.into())).collect()
    }

    fn id() -> ScriptRunId {
        ScriptRunId::parse("x_01JD3X9A2K0000000000000000").unwrap_or_else(|e| panic!("{e}"))
    }

    #[test]
    fn the_persons_environment_less_papote_and_proxies_then_ours_then_the_scripts() {
        let inherited = os(&[
            ("Path", r"C:\bin"),
            ("PAPOTE_TOKEN", "x"),
            ("papote_data", "y"),
            ("https_proxy", "http://127.0.0.1:9"),
            ("HTTP_PROXY", "http://127.0.0.1:9"),
            ("FORCE_COLOR", "0"),
            ("HOME", "/home/me"),
        ]);
        let script = vec![
            ("PATH".to_owned(), r"C:\mine".to_owned()),
            ("A".into(), "1".into()),
        ];
        let env = run_env(inherited, &id(), &script, true).unwrap_or_default();
        assert_eq!(
            env,
            os(&[
                ("Path", r"C:\mine"),
                ("FORCE_COLOR", "1"),
                ("HOME", "/home/me"),
                ("CLICOLOR_FORCE", "1"),
                ("PAPOTE_RUN", "x_01JD3X9A2K0000000000000000"),
                ("A", "1"),
            ])
        );
        assert_eq!(get(&env, "PATH", true), Some(OsStr::new(r"C:\mine")));
        assert_eq!(get(&env, "PATH", false), None, "Unix names keep their case");
    }

    #[test]
    fn script_env_names_and_values_are_checked() {
        for (name, value) in [
            ("1A", "x"),
            ("A-B", "x"),
            ("", "x"),
            ("PAPOTE_X", "x"),
            ("Papote_x", "x"),
            ("OK", "a\0b"),
        ] {
            assert!(check_env_entry(name, value).is_err(), "{name:?}");
        }
        let long = "v".repeat(MAX_ENV_VALUE_BYTES + 1);
        assert!(check_env_entry("OK", &long).is_err());
        assert!(check_env_entry("_ok_9", &long[1..]).is_ok());
        let refused = run_env(
            Vec::new(),
            &id(),
            &[("PAPOTE_RUN".into(), "x".into())],
            false,
        );
        assert!(matches!(refused, Err(RunError::BadEnv { .. })));
    }
}
