//! Is Claude Code usable here? Found, recent enough, and signed in (wiki: Claude Code provider
//! › Selection and visibility). The sidecar asks at its start and on each Detect (Settings ›
//! Providers & models). The login itself stays in Claude Code's own store: only `claude auth
//! status`'s JSON is read, never a credential.

use crate::command::allowed_env;
use papote_core::provider_list::{ClaudeCheck, ClaudeProblem};
use papote_process::{Finished, Limits, ProcessError, Spec, run};
use serde_json::Value;
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::time::Duration;

/// The oldest `claude` accepted. 2.1.358 is the first checked to defer a tool of the request
/// to its `ToolSearch` (a session that resumes with tools added, [`crate::kept`]): an older
/// one does not list `ToolSearch` then, and the deferred tools could never be loaded.
pub const MIN_VERSION: (u64, u64, u64) = (2, 1, 358);

/// Overrides the lookup of `claude`.
pub const PATH_VAR: &str = "PAPOTE_CLAUDE_PATH";

/// How long each of the two checks may take.
pub const CHECK_TIMEOUT: Duration = Duration::from_secs(5);

/// Where `claude` is, from `vars` (the environment): `PAPOTE_CLAUDE_PATH`, else `claude` on
/// `PATH`, else `~/.local/bin`. On Windows only an `.exe` is accepted: an npm `claude.cmd`
/// is a batch file, which cannot be started safely with arbitrary arguments.
pub fn locate(var: impl Fn(&str) -> Option<OsString>) -> Option<PathBuf> {
    locate_program("claude", Some(PATH_VAR), var)
}

/// Where the program `stem` is, the way `claude` is found: the override variable when one is
/// named and set, else on `PATH`, else in `~/.local/bin`; on Windows only `<stem>.exe`.
pub fn locate_program(
    stem: &str,
    override_var: Option<&str>,
    var: impl Fn(&str) -> Option<OsString>,
) -> Option<PathBuf> {
    let exe = format!("{stem}{}", if cfg!(windows) { ".exe" } else { "" });
    if let Some(given) = override_var.and_then(&var).filter(|v| !v.is_empty()) {
        let given = PathBuf::from(given);
        return (given.is_file() && runnable(&given)).then_some(given);
    }
    let on_path = var("PATH")
        .map(|p| std::env::split_paths(&p).collect::<Vec<_>>())
        .unwrap_or_default()
        .into_iter()
        .map(|dir| dir.join(&exe))
        .find(|p| p.is_file());
    let home = if cfg!(windows) { "USERPROFILE" } else { "HOME" };
    on_path.or_else(|| {
        let local = PathBuf::from(var(home)?)
            .join(".local")
            .join("bin")
            .join(&exe);
        local.is_file().then_some(local)
    })
}

fn runnable(path: &Path) -> bool {
    !cfg!(windows)
        || path
            .extension()
            .is_some_and(|e| e.eq_ignore_ascii_case("exe"))
}

/// Checks `claude`: `given` when the caller names one (`--claude-path`), else the one
/// [`locate`] finds; each run bounded by `timeout`. Says the sidecar's `CLAUDE_CONFIG_DIR`
/// whether or not one was found. A `given` that is not an `.exe` on Windows is refused
/// unrun, as [`locate`] refuses it.
pub async fn detect(given: Option<&Path>, timeout: Duration) -> ClaudeCheck {
    let path = given
        .map(Path::to_owned)
        .or_else(|| locate(|k| std::env::var_os(k)));
    let mut found = match path {
        Some(path) if !runnable(&path) => not_an_exe(path),
        Some(path) => check(&path, timeout).await,
        None => ClaudeCheck::not_found(),
    };
    found.config_dir = config_dir(std::env::var_os(CONFIG_DIR_VAR));
    found
}

/// The check of a `claude` that is not an `.exe` on Windows (an npm `claude.cmd`, say).
fn not_an_exe(path: PathBuf) -> ClaudeCheck {
    ClaudeCheck {
        path: Some(path),
        problem: Some(failed(
            "on Windows only claude.exe is accepted: a batch file cannot be started safely \
             with arbitrary arguments",
        )),
        ..ClaudeCheck::default()
    }
}

/// The variable that moves Claude Code's folder (`~/.claude` by default).
pub const CONFIG_DIR_VAR: &str = "CLAUDE_CONFIG_DIR";

/// `CLAUDE_CONFIG_DIR`'s value as a folder; `None` when unset or blank.
pub(crate) fn config_dir(value: Option<OsString>) -> Option<PathBuf> {
    value
        .filter(|v| !v.to_string_lossy().trim().is_empty())
        .map(PathBuf::from)
}

/// `claude --version`, then `claude auth status`, with the segment's clean environment.
pub async fn check(path: &Path, timeout: Duration) -> ClaudeCheck {
    let limits = Limits {
        timeout,
        max_output: 64 * 1024,
    };
    let spec = |args: &[&str]| {
        let mut spec = Spec::new(path).args(args).env_clear();
        for (k, v) in allowed_env(std::env::vars_os()) {
            spec = spec.env(k, v);
        }
        spec
    };
    let mut found = ClaudeCheck {
        path: Some(path.to_owned()),
        ..ClaudeCheck::default()
    };
    let call = |args| {
        let spec = spec(args);
        async move { run(&spec, limits).await }
    };
    found.problem = steps(&mut found, call).await.err();
    found
}

/// `--version`, then `auth status`, filling `found` as they answer; the first problem met.
async fn steps<F>(
    found: &mut ClaudeCheck,
    run: impl Fn(&'static [&'static str]) -> F,
) -> Result<(), ClaudeProblem>
where
    F: Future<Output = Result<Finished, ProcessError>>,
{
    let version = match run(&["--version"]).await {
        Ok(f) if f.status.is_some_and(|s| s.success()) => {
            String::from_utf8_lossy(&f.stdout).trim().to_owned()
        }
        Ok(f) if f.timed_out() => return Err(failed("--version timed out")),
        Ok(_) => return Err(failed("--version failed")),
        Err(e) => return Err(failed(format!("could not start: {e}"))),
    };
    let version = parse_version(&version).ok_or_else(|| failed("printed no version"))?;
    found.version = Some(dotted(version));
    if version < MIN_VERSION {
        return Err(ClaudeProblem::TooOld {
            minimum: dotted(MIN_VERSION),
        });
    }
    // The JSON is read, not the exit code.
    let status = match run(&["auth", "status"]).await {
        Ok(f) if !f.timed_out() => f.stdout,
        Ok(_) => return Err(failed("auth status timed out")),
        Err(e) => return Err(failed(format!("could not start: {e}"))),
    };
    found.sign_in = Some(signed_in(&status).ok_or(ClaudeProblem::NotSignedIn)?);
    found.subscription = subscription(&status);
    found.email = text_field(&status, "email");
    found.org_name = text_field(&status, "orgName");
    Ok(())
}

/// A run that could not be made or read, in `words`.
fn failed(words: impl Into<String>) -> ClaudeProblem {
    ClaudeProblem::CheckFailed(words.into())
}

/// `2.1.319 (Claude Code)` → `(2, 1, 319)`.
pub(crate) fn parse_version(text: &str) -> Option<(u64, u64, u64)> {
    let word = text.split_whitespace().next()?;
    let mut parts = word.split('.').map(|p| p.parse::<u64>().ok());
    Some((parts.next()??, parts.next()??, parts.next()??))
}

fn dotted((a, b, c): (u64, u64, u64)) -> String {
    format!("{a}.{b}.{c}")
}

/// The sign-in method when `claude auth status` says `"loggedIn": true`.
pub(crate) fn signed_in(json: &[u8]) -> Option<String> {
    let v: Value = serde_json::from_slice(json).ok()?;
    (v["loggedIn"] == Value::Bool(true))
        .then(|| v["authMethod"].as_str().unwrap_or("unknown").to_owned())
}

/// The plan name, `subscriptionType` of `claude auth status` (`max`), when it says one.
pub(crate) fn subscription(json: &[u8]) -> Option<String> {
    text_field(json, "subscriptionType")
}

/// The text field `key` of `claude auth status`'s JSON (`email`, `orgName`), when it is a
/// string that is not blank. Read only once signed in, so a signed-out answer says nothing.
pub(crate) fn text_field(json: &[u8], key: &str) -> Option<String> {
    let v: Value = serde_json::from_slice(json).ok()?;
    v[key]
        .as_str()
        .filter(|s| !s.trim().is_empty())
        .map(str::to_owned)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::process::ExitStatus;

    /// An exit status of 0, as a run that succeeded reports it.
    fn exited_ok() -> ExitStatus {
        #[cfg(unix)]
        use std::os::unix::process::ExitStatusExt;
        #[cfg(windows)]
        use std::os::windows::process::ExitStatusExt;
        ExitStatus::from_raw(0)
    }

    #[test]
    fn versions_compare_by_number() {
        assert_eq!(parse_version("2.1.319 (Claude Code)"), Some((2, 1, 319)));
        assert!(parse_version("2.1.400").unwrap() > MIN_VERSION);
        assert!(parse_version("2.1.99").unwrap() < MIN_VERSION);
        assert_eq!(parse_version("Claude Code"), None);
    }

    #[test]
    fn the_status_json_says_who_is_signed_in() {
        let seen = br#"{"loggedIn": true, "authMethod": "claude.ai", "subscriptionType": "max"}"#;
        assert_eq!(signed_in(seen).as_deref(), Some("claude.ai"));
        assert_eq!(signed_in(br#"{"loggedIn": false}"#), None);
        assert_eq!(signed_in(b"Not logged in"), None);
        assert_eq!(subscription(seen).as_deref(), Some("max"));
        assert_eq!(subscription(br#"{"loggedIn": true}"#), None);
        assert_eq!(subscription(b"Not logged in"), None);
    }

    #[test]
    fn the_status_json_names_the_account() {
        let seen = br#"{"loggedIn": true, "authMethod": "claude.ai", "email": "a@b.c", "orgName": "Acme"}"#;
        assert_eq!(text_field(seen, "email").as_deref(), Some("a@b.c"));
        assert_eq!(text_field(seen, "orgName").as_deref(), Some("Acme"));
        let bare = br#"{"loggedIn": true, "authMethod": "claude.ai"}"#;
        assert_eq!(text_field(bare, "email"), None);
        assert_eq!(text_field(bare, "orgName"), None);
        let blank = br#"{"loggedIn": true, "email": " ", "orgName": "", "subscriptionType": null}"#;
        assert_eq!(text_field(blank, "email"), None);
        assert_eq!(text_field(blank, "orgName"), None);
        assert_eq!(subscription(blank), None);
        assert_eq!(text_field(br#"{"email": 7}"#, "email"), None);
        assert_eq!(text_field(b"Not logged in", "email"), None);
    }

    #[tokio::test]
    async fn the_account_is_kept_only_when_signed_in() {
        let answer = |status: &'static [u8]| {
            move |args: &'static [&'static str]| {
                let stdout = if args == ["--version"] {
                    b"2.1.400 (Claude Code)".to_vec()
                } else {
                    status.to_vec()
                };
                async move {
                    Ok::<_, ProcessError>(Finished {
                        status: Some(exited_ok()),
                        stdout,
                        stderr: Vec::new(),
                        dropped: (0, 0),
                        cut: false,
                    })
                }
            }
        };
        let mut found = ClaudeCheck::default();
        let account: &[u8] = br#"{"loggedIn": true, "authMethod": "claude.ai", "email": "a@b.c", "orgName": "Acme", "subscriptionType": "max"}"#;
        assert_eq!(steps(&mut found, answer(account)).await, Ok(()));
        assert_eq!(found.email.as_deref(), Some("a@b.c"));
        assert_eq!(found.org_name.as_deref(), Some("Acme"));
        assert_eq!(found.subscription.as_deref(), Some("max"));

        let mut found = ClaudeCheck::default();
        let signed_out: &[u8] = br#"{"loggedIn": false, "email": "a@b.c", "orgName": "Acme"}"#;
        assert_eq!(
            steps(&mut found, answer(signed_out)).await,
            Err(ClaudeProblem::NotSignedIn)
        );
        assert_eq!((found.email, found.org_name), (None, None));
    }

    #[test]
    fn a_blank_config_dir_is_none() {
        assert_eq!(config_dir(None), None);
        assert_eq!(config_dir(Some(" ".into())), None);
        assert_eq!(
            config_dir(Some("/x/.claude".into())),
            Some(PathBuf::from("/x/.claude"))
        );
    }

    #[test]
    fn the_override_wins_and_a_batch_shim_is_refused_on_windows() {
        let dir = tempfile::tempdir().unwrap();
        let exe = dir.path().join(if cfg!(windows) {
            "claude.exe"
        } else {
            "claude"
        });
        std::fs::write(&exe, b"").unwrap();
        let cmd = dir.path().join("claude.cmd");
        std::fs::write(&cmd, b"").unwrap();
        let with = |name: &'static str, value: PathBuf| {
            move |k: &str| (k == name).then(|| value.clone().into_os_string())
        };
        assert_eq!(locate(with(PATH_VAR, exe.clone())), Some(exe.clone()));
        if cfg!(windows) {
            assert_eq!(locate(with(PATH_VAR, cmd)), None);
        }
        assert_eq!(locate(with("PATH", dir.path().to_owned())), Some(exe));
        assert_eq!(locate(|_| None), None);
    }

    #[cfg(windows)]
    #[tokio::test]
    async fn a_given_batch_file_is_refused_unrun() {
        let dir = tempfile::tempdir().unwrap();
        let cmd = dir.path().join("claude.cmd");
        std::fs::write(&cmd, b"@echo 9.9.9 (Claude Code)").unwrap();
        let found = detect(Some(&cmd), CHECK_TIMEOUT).await;
        assert_eq!(found.path, Some(cmd));
        assert_eq!(found.version, None, "never run");
        let Some(ClaudeProblem::CheckFailed(said)) = found.problem else {
            panic!("{:?}", found.problem);
        };
        assert!(said.contains("only claude.exe"), "{said}");
    }
}
