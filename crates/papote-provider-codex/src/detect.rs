//! Is the Codex CLI usable here? Found, and signed in. The sidecar asks at its start and on each
//! Detect (Settings › Providers & models). The sign-in stays in the CLI's own store: `codex
//! login status` is run, and only the method it names is kept, never what it printed (it shows
//! part of an API key).
//!
//! On Windows only an `.exe` is started. npm installs `codex.cmd`, a batch launcher that would
//! hand the segment's arguments to `cmd.exe`; the native program it launches is looked for in
//! the npm package beside it instead.

use crate::command::{allowed_env, is_batch};
use papote_core::provider_list::CodexCheck;
use papote_process::{Finished, Limits, ProcessError, Spec, run};
use std::ffi::OsString;
use std::future::Future;
use std::path::{Path, PathBuf};
use std::time::Duration;

/// Overrides the lookup of `codex`.
pub const PATH_VAR: &str = "PAPOTE_CODEX_PATH";

/// How long each of the two checks may take.
pub const CHECK_TIMEOUT: Duration = Duration::from_secs(5);

/// The program's file name.
fn exe() -> &'static str {
    if cfg!(windows) { "codex.exe" } else { "codex" }
}

/// Where the native program of npm's package is, from the folder of its `codex.cmd`
/// (`<prefix>\node_modules\@openai\codex\vendor\<target>\codex\codex.exe`).
fn npm_native(launcher_dir: &Path) -> PathBuf {
    let target = if cfg!(target_arch = "aarch64") {
        "aarch64-pc-windows-msvc"
    } else {
        "x86_64-pc-windows-msvc"
    };
    [
        "node_modules",
        "@openai",
        "codex",
        "vendor",
        target,
        "codex",
        "codex.exe",
    ]
    .iter()
    .fold(launcher_dir.to_owned(), |p, part| p.join(part))
}

/// Where `codex` is, from `var` (the environment): `PAPOTE_CODEX_PATH`, else `codex` on
/// `PATH`, else `~/.local/bin`, else (Windows) the native program of an npm `codex.cmd` on
/// `PATH`. A batch file is never returned.
pub fn locate(var: impl Fn(&str) -> Option<OsString>) -> Option<PathBuf> {
    if let Some(given) = var(PATH_VAR).filter(|v| !v.is_empty()) {
        let given = PathBuf::from(given);
        return (given.is_file() && runnable(&given)).then_some(given);
    }
    let dirs: Vec<PathBuf> = var("PATH")
        .map(|p| std::env::split_paths(&p).collect())
        .unwrap_or_default();
    if let Some(found) = dirs.iter().map(|d| d.join(exe())).find(|p| p.is_file()) {
        return Some(found);
    }
    let home = var(if cfg!(windows) { "USERPROFILE" } else { "HOME" });
    let local = home.map(|h| PathBuf::from(h).join(".local").join("bin").join(exe()));
    if let Some(local) = local.filter(|p| p.is_file()) {
        return Some(local);
    }
    if !cfg!(windows) {
        return None;
    }
    dirs.iter()
        .filter(|d| d.join("codex.cmd").is_file())
        .map(|d| npm_native(d))
        .find(|p| p.is_file())
}

/// On Windows, only an `.exe`; elsewhere, any file but a batch file.
fn runnable(path: &Path) -> bool {
    if cfg!(windows) {
        path.extension()
            .is_some_and(|e| e.eq_ignore_ascii_case("exe"))
    } else {
        !is_batch(path)
    }
}

/// Checks the `codex` [`locate`] finds: `--version`, then `login status`, each bounded by
/// `timeout`, with a segment's clean environment.
pub async fn detect(timeout: Duration) -> CodexCheck {
    let found = tokio::task::spawn_blocking(|| locate(|k| std::env::var_os(k)))
        .await
        .ok()
        .flatten();
    match found {
        Some(path) => check(&path, timeout).await,
        None => CodexCheck::default(),
    }
}

/// `codex --version`, then `codex login status`.
pub async fn check(path: &Path, timeout: Duration) -> CodexCheck {
    let limits = Limits {
        timeout,
        max_output: 64 * 1024,
    };
    let env = allowed_env(std::env::vars_os());
    let call = |args: &'static [&'static str]| {
        let mut spec = Spec::new(path).args(args).env_clear();
        for (k, v) in &env {
            spec = spec.env(k, v);
        }
        async move { run(&spec, limits).await }
    };
    let mut found = CodexCheck {
        path: Some(path.to_owned()),
        ..CodexCheck::default()
    };
    found.failure = steps(&mut found, call).await.err();
    found
}

/// `--version`, then `login status`, filling `found` as they answer; the words of the first
/// run that failed.
async fn steps<F>(
    found: &mut CodexCheck,
    run: impl Fn(&'static [&'static str]) -> F,
) -> Result<(), String>
where
    F: Future<Output = Result<Finished, ProcessError>>,
{
    let printed = match run(&["--version"]).await {
        Ok(f) if f.status.is_some_and(|s| s.success()) => f.stdout,
        Ok(f) if f.timed_out() => return Err("--version timed out".into()),
        Ok(_) => return Err("--version failed".into()),
        Err(e) => return Err(format!("could not start: {e}")),
    };
    let version = parse_version(&String::from_utf8_lossy(&printed))
        .ok_or_else(|| "printed no version".to_owned())?;
    found.version = Some(version);
    let status = match run(&["login", "status"]).await {
        Ok(f) if f.timed_out() => return Err("login status timed out".into()),
        Ok(f) => f,
        Err(e) => return Err(format!("could not start: {e}")),
    };
    // The CLI says it on stderr or stdout depending on its version: both are read.
    let mut said = status.stdout;
    said.extend_from_slice(&status.stderr);
    let succeeded = status.status.is_some_and(|s| s.success());
    found.sign_in = sign_in(succeeded, &String::from_utf8_lossy(&said));
    Ok(())
}

/// `codex-cli 0.98.0` → `0.98.0`: the first word that starts with a digit and holds a dot.
pub(crate) fn parse_version(text: &str) -> Option<String> {
    text.split_whitespace()
        .find(|w| w.starts_with(|c: char| c.is_ascii_digit()) && w.contains('.'))
        .map(str::to_owned)
}

/// The sign-in method `login status` names, when it says one is signed in: it exits with
/// success then (`Logged in using ChatGPT`, `Logged in using an API key - sk-…`). Only the
/// method is kept.
pub(crate) fn sign_in(succeeded: bool, said: &str) -> Option<String> {
    let lower = said.to_ascii_lowercase();
    if !succeeded || lower.contains("not logged in") {
        return None;
    }
    let method = if lower.contains("chatgpt") {
        "ChatGPT"
    } else if lower.contains("api key") {
        "API key"
    } else {
        "signed in"
    };
    Some(method.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::process::ExitStatus;

    fn exit(code: u32) -> ExitStatus {
        #[cfg(unix)]
        use std::os::unix::process::ExitStatusExt;
        #[cfg(windows)]
        use std::os::windows::process::ExitStatusExt;
        #[cfg(unix)]
        let code = (code as i32) << 8;
        ExitStatus::from_raw(code)
    }

    fn answered(code: u32, stdout: &[u8], stderr: &[u8]) -> Finished {
        Finished {
            status: Some(exit(code)),
            stdout: stdout.to_vec(),
            stderr: stderr.to_vec(),
            dropped: (0, 0),
            cut: false,
        }
    }

    /// A `codex` that prints `version` and answers `login status` with `status`.
    fn codex(
        version: &'static [u8],
        status: (u32, &'static [u8]),
    ) -> impl Fn(&'static [&'static str]) -> std::future::Ready<Result<Finished, ProcessError>>
    {
        move |args| {
            std::future::ready(Ok(if args == ["--version"] {
                answered(0, version, b"")
            } else {
                answered(status.0, b"", status.1)
            }))
        }
    }

    #[test]
    fn the_version_is_the_dotted_word() {
        assert_eq!(
            parse_version("codex-cli 0.98.0\n").as_deref(),
            Some("0.98.0")
        );
        assert_eq!(parse_version("codex-cli").as_deref(), None);
    }

    #[test]
    fn only_the_method_of_a_sign_in_is_kept() {
        assert_eq!(
            sign_in(true, "Logged in using ChatGPT").as_deref(),
            Some("ChatGPT")
        );
        let key = sign_in(true, "Logged in using an API key - sk-proj-***ABCDE");
        assert_eq!(key.as_deref(), Some("API key"), "never the key's part");
        assert_eq!(sign_in(false, "Not logged in"), None);
        assert_eq!(sign_in(true, "Not logged in"), None);
        assert_eq!(sign_in(false, "Logged in using ChatGPT"), None);
    }

    #[tokio::test]
    async fn found_and_signed_in_is_available_and_signed_out_is_not() {
        let mut found = CodexCheck::default();
        let run = codex(b"codex-cli 0.98.0", (0, b"Logged in using ChatGPT\n"));
        assert_eq!(steps(&mut found, run).await, Ok(()));
        assert_eq!(found.version.as_deref(), Some("0.98.0"));
        assert_eq!(found.sign_in.as_deref(), Some("ChatGPT"));

        let mut found = CodexCheck {
            path: Some(PathBuf::from("/bin/codex")),
            ..CodexCheck::default()
        };
        let run = codex(b"codex-cli 0.98.0", (1, b"Not logged in\n"));
        assert_eq!(steps(&mut found, run).await, Ok(()));
        assert_eq!(found.sign_in, None);
        assert!(!found.usable());
        assert_eq!(
            found.problem_kind(),
            Some(papote_core::provider_list::ProviderProblem::NotSignedIn)
        );
    }

    #[tokio::test]
    async fn a_version_run_that_fails_is_a_failed_check() {
        let mut found = CodexCheck::default();
        let run = |_: &'static [&'static str]| {
            std::future::ready(Ok::<_, ProcessError>(answered(2, b"", b"boom")))
        };
        assert_eq!(
            steps(&mut found, run).await,
            Err("--version failed".to_owned())
        );
        let run = codex(b"hello", (0, b""));
        assert_eq!(
            steps(&mut found, run).await,
            Err("printed no version".to_owned())
        );
    }

    #[test]
    fn the_override_wins_and_a_batch_file_is_never_returned() {
        let dir = tempfile::tempdir().unwrap();
        let program = dir.path().join(exe());
        std::fs::write(&program, b"").unwrap();
        let cmd = dir.path().join("codex.cmd");
        std::fs::write(&cmd, b"").unwrap();
        let with = |pairs: Vec<(&'static str, PathBuf)>| {
            move |k: &str| {
                pairs
                    .iter()
                    .find(|(n, _)| *n == k)
                    .map(|(_, v)| v.clone().into_os_string())
            }
        };
        assert_eq!(
            locate(with(vec![(PATH_VAR, program.clone())])),
            Some(program.clone())
        );
        assert_eq!(locate(with(vec![(PATH_VAR, cmd.clone())])), None);
        assert_eq!(
            locate(with(vec![("PATH", dir.path().to_owned())])),
            Some(program)
        );
        assert_eq!(locate(|_| None), None);
    }

    #[cfg(windows)]
    #[test]
    fn an_npm_launcher_leads_to_its_native_program() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("codex.cmd"), b"").unwrap();
        let path = OsString::from(dir.path());
        let env = |k: &str| (k == "PATH").then(|| path.clone());
        assert_eq!(locate(env), None, "the launcher alone is not started");
        let native = npm_native(dir.path());
        std::fs::create_dir_all(native.parent().unwrap()).unwrap();
        std::fs::write(&native, b"").unwrap();
        assert_eq!(locate(env), Some(native));
    }
}
