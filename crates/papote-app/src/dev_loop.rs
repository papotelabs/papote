//! The dev loop: Papote run by its own dev script (`shell/scripts/papote-app-dev.mjs`), which
//! rebuilds and relaunches it when the app asks, so that an agent working on Papote inside
//! Papote can ask the person for a restart (`papote.request_restart`).
//!
//! The contract with the script, read in debug builds only (a release build ignores both):
//! - `PAPOTE_DEV_LOOP_REQUEST`: the absolute path of the request file. Its presence turns the
//!   loop on. [`dev_restart`] writes the file, then the app exits; the script, seeing the file,
//!   deletes it, rebuilds and relaunches. An exit without the file ends the script.
//! - `PAPOTE_DEV_LOOP_BUILD_FAILED`: the absolute path of the log of a rebuild that failed; the
//!   script then relaunched the last binaries that built.

use crate::MAIN;
use serde::Serialize;
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::sync::{Arc, OnceLock};
use tauri::{AppHandle, Runtime, State, Webview};
use tauri_plugin_opener::OpenerExt;
use ts_rs::TS;

/// The request file's variable.
pub const REQUEST_VAR: &str = "PAPOTE_DEV_LOOP_REQUEST";
/// The failed build's log's variable.
pub const BUILD_FAILED_VAR: &str = "PAPOTE_DEV_LOOP_BUILD_FAILED";

/// What the dev script told this launch. Inactive (both `None`) in a release build, or when
/// the script did not start the app.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DevLoop {
    /// Where [`dev_restart`] writes its request; `Some` iff the loop is active.
    pub request: Option<PathBuf>,
    /// The log of the rebuild that failed before this launch, while the loop is active.
    pub build_failed_log: Option<PathBuf>,
    /// The first error line of that log, read at the first [`DevLoop::status`] and kept: the
    /// log does not change while this launch runs, and a clone shares the cell.
    first_error: Arc<OnceLock<Option<String>>>,
}

impl DevLoop {
    /// Reads the two variables through `var`, only when `debug` (the build's
    /// `debug_assertions`). An empty or relative path counts as unset: the script always
    /// passes absolute ones, and a relative one would land wherever the app's working folder
    /// is. The failed build's log is kept only while the loop is active.
    pub fn from_env(debug: bool, var: impl Fn(&str) -> Option<OsString>) -> Self {
        if !debug {
            return Self::default();
        }
        let path = |name: &str| var(name).map(PathBuf::from).filter(|p| p.is_absolute());
        let request = path(REQUEST_VAR);
        let build_failed_log = request.as_ref().and_then(|_| path(BUILD_FAILED_VAR));
        Self {
            request,
            build_failed_log,
            first_error: Arc::default(),
        }
    }

    /// Whether the loop is active.
    pub fn active(&self) -> bool {
        self.request.is_some()
    }

    /// What `dev_loop_status` answers.
    pub fn status(&self) -> DevLoopStatus {
        DevLoopStatus {
            active: self.active(),
            build_failed_log: self
                .build_failed_log
                .as_ref()
                .map(|p| p.display().to_string()),
            first_error: self.build_failed_log.as_deref().and_then(|log| {
                self.first_error
                    .get_or_init(|| {
                        std::fs::read_to_string(log)
                            .ok()
                            .and_then(|text| first_error(&text))
                    })
                    .clone()
            }),
        }
    }
}

/// How many characters of the first error line the status carries.
const FIRST_ERROR_MAX: usize = 300;

/// The first line of a build log that starts with `error` (after its colour codes and leading
/// blanks), without the colour codes, cut to [`FIRST_ERROR_MAX`] characters; `None` when no
/// line does. Cargo colours the word when its output is captured through a terminal-like pipe.
pub fn first_error(log: &str) -> Option<String> {
    log.lines()
        .map(strip_ansi)
        .find(|line| line.trim_start().starts_with("error"))
        .map(|line| line.trim().chars().take(FIRST_ERROR_MAX).collect())
}

/// Removes ANSI escape sequences: `ESC [ params final-byte` (colours, cursor moves), and a
/// bare `ESC` with the character after it.
fn strip_ansi(line: &str) -> String {
    let mut out = String::with_capacity(line.len());
    let mut chars = line.chars();
    while let Some(c) = chars.next() {
        if c != '\u{1b}' {
            out.push(c);
        } else if chars.as_str().starts_with('[') {
            chars.next();
            for f in chars.by_ref() {
                if ('\u{40}'..='\u{7e}').contains(&f) {
                    break;
                }
            }
        } else {
            chars.next();
        }
    }
    out
}

/// `dev_loop_status`'s answer, for the shell.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct DevLoopStatus {
    /// Papote runs in its dev loop: the restart button of `papote.request_restart` works.
    pub active: bool,
    /// The log of the rebuild that failed before this launch (the app runs the last binaries
    /// that built); absent when the last rebuild succeeded or none was made.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub build_failed_log: Option<String>,
    /// The first line of that log that starts with `error`, colour codes removed, at most 300
    /// characters: what the toast shows. Absent when the log cannot be read or has no such line.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub first_error: Option<String>,
}

/// The refusal when the loop is not active.
pub const NOT_ACTIVE: &str = "Papote is not running in its dev loop, so it cannot restart itself.";

/// Whether Papote runs in its dev loop, and whether the last rebuild failed. Main window only.
#[tauri::command]
pub async fn dev_loop_status<R: Runtime>(
    webview: Webview<R>,
    dev_loop: State<'_, DevLoop>,
) -> Result<DevLoopStatus, String> {
    main_only(&webview)?;
    // The first call reads the build log: off the async threads.
    let dev_loop = dev_loop.inner().clone();
    tauri::async_runtime::spawn_blocking(move || dev_loop.status())
        .await
        .map_err(|e| format!("The dev loop's status could not be read ({e})."))
}

/// **Rebuild and restart**: writes the request file, then exits the app, which stops
/// `papote-server` as any exit does; the dev script then rebuilds and relaunches. Refused when
/// the loop is not active, or when the file cannot be written (the app then keeps running).
/// Main window only.
#[tauri::command]
pub async fn dev_restart<R: Runtime>(
    webview: Webview<R>,
    app: AppHandle<R>,
    dev_loop: State<'_, DevLoop>,
) -> Result<(), String> {
    main_only(&webview)?;
    let Some(request) = dev_loop.request.clone() else {
        return Err(NOT_ACTIVE.into());
    };
    let stamp = crate::log_file::now_ms().to_string();
    let path = request.clone();
    tauri::async_runtime::spawn_blocking(move || std::fs::write(&path, stamp))
        .await
        .map_err(|e| format!("The restart request could not be written ({e})."))?
        .map_err(|e| {
            format!(
                "The restart request {} could not be written ({e}).",
                request.display()
            )
        })?;
    crate::say(&app, "exiting to be rebuilt and restarted (dev loop)");
    app.exit(0);
    Ok(())
}

/// **Open the build log**: opens the failed rebuild's log with the system's default program for
/// its file type, the way `boot_open_logs` opens `papote.log`. Refused outside the loop, and
/// when no rebuild failed. Main window only; it takes no path from the shell.
#[tauri::command]
pub async fn dev_open_build_log<R: Runtime>(
    webview: Webview<R>,
    app: AppHandle<R>,
    dev_loop: State<'_, DevLoop>,
) -> Result<(), String> {
    main_only(&webview)?;
    let log = build_log_to_open(&dev_loop)?;
    app.opener()
        .open_path(log.to_string_lossy().into_owned(), None::<&str>)
        .map_err(|e| format!("The build log {} could not be opened ({e}).", log.display()))
}

/// The log `dev_open_build_log` opens, or the sentence saying why there is none.
fn build_log_to_open(dev_loop: &DevLoop) -> Result<&Path, String> {
    if !dev_loop.active() {
        return Err("Papote is not running in its dev loop, so there is no build log.".into());
    }
    dev_loop
        .build_failed_log
        .as_deref()
        .ok_or_else(|| "The last rebuild did not fail, so there is no build log to open.".into())
}

fn main_only<R: Runtime>(webview: &Webview<R>) -> Result<(), String> {
    if webview.label() == MAIN {
        Ok(())
    } else {
        Err("Only Papote's main window may restart Papote.".into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    fn abs(name: &str) -> PathBuf {
        std::env::temp_dir().join(name)
    }

    fn read(debug: bool, vars: &[(&str, PathBuf)]) -> DevLoop {
        let vars: HashMap<String, OsString> = vars
            .iter()
            .map(|(k, v)| ((*k).to_owned(), v.clone().into_os_string()))
            .collect();
        DevLoop::from_env(debug, |name| vars.get(name).cloned())
    }

    #[test]
    fn the_loop_is_active_with_an_absolute_request_file_in_a_debug_build() {
        let on = read(true, &[(REQUEST_VAR, abs("req"))]);
        assert_eq!(on.request, Some(abs("req")));
        assert_eq!(
            on.status(),
            DevLoopStatus {
                active: true,
                build_failed_log: None,
                first_error: None
            }
        );
        assert_eq!(read(true, &[]), DevLoop::default());
        assert!(!read(true, &[(REQUEST_VAR, PathBuf::new())]).active());
        assert!(!read(true, &[(REQUEST_VAR, PathBuf::from("req"))]).active());
    }

    #[test]
    fn a_release_build_ignores_both_variables() {
        let vars = [(REQUEST_VAR, abs("req")), (BUILD_FAILED_VAR, abs("log"))];
        assert_eq!(read(false, &vars), DevLoop::default());
    }

    #[test]
    fn the_first_error_is_the_first_line_starting_with_error_without_colours() {
        let log = "   Compiling x\nwarning: unused\n\u{1b}[1m\u{1b}[31merror[E0063]\u{1b}[0m\u{1b}[1m: missing field `a`\u{1b}[0m\nerror: second\n";
        assert_eq!(
            first_error(log).as_deref(),
            Some("error[E0063]: missing field `a`")
        );
    }

    #[test]
    fn no_error_line_gives_no_first_error() {
        assert_eq!(first_error(""), None);
        assert_eq!(first_error("warning: x\n  not an error: y\n"), None);
    }

    #[test]
    fn a_long_error_line_is_cut_to_300_characters() {
        let log = format!("error: {}", "é".repeat(500));
        assert_eq!(first_error(&log).unwrap().chars().count(), 300);
    }

    #[test]
    fn the_status_reads_the_log_once_and_tolerates_a_missing_file() {
        let dir = std::env::temp_dir().join(format!("papote-devloop-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let log = dir.join("build-failed.log");
        std::fs::write(&log, "ok\nerror: first\n").unwrap();
        let vars = [(REQUEST_VAR, abs("req")), (BUILD_FAILED_VAR, log.clone())];
        let dev_loop = read(true, &vars);
        assert_eq!(
            dev_loop.status().first_error.as_deref(),
            Some("error: first")
        );
        std::fs::write(&log, "error: changed\n").unwrap();
        assert_eq!(
            dev_loop.status().first_error.as_deref(),
            Some("error: first")
        );
        std::fs::remove_dir_all(&dir).unwrap();
        assert_eq!(read(true, &vars).status().first_error, None);
    }

    #[test]
    fn the_build_log_opens_only_in_the_loop_after_a_failed_build() {
        let none = read(true, &[]);
        assert!(build_log_to_open(&none).unwrap_err().contains("dev loop"));
        let ok = read(true, &[(REQUEST_VAR, abs("req"))]);
        assert!(build_log_to_open(&ok).unwrap_err().contains("did not fail"));
        let failed = read(
            true,
            &[(REQUEST_VAR, abs("req")), (BUILD_FAILED_VAR, abs("log"))],
        );
        assert_eq!(build_log_to_open(&failed), Ok(abs("log").as_path()));
    }

    #[test]
    fn the_failed_build_log_is_told_only_while_the_loop_is_active() {
        let both = read(
            true,
            &[(REQUEST_VAR, abs("req")), (BUILD_FAILED_VAR, abs("log"))],
        );
        let status = serde_json::to_value(both.status()).unwrap();
        assert_eq!(
            status,
            serde_json::json!({ "active": true, "buildFailedLog": abs("log").display().to_string() })
        );
        assert_eq!(
            read(true, &[(BUILD_FAILED_VAR, abs("log"))]),
            DevLoop::default()
        );
        let inactive = serde_json::to_value(DevLoop::default().status()).unwrap();
        assert_eq!(inactive, serde_json::json!({ "active": false }));
    }
}

#[cfg(test)]
#[path = "dev_loop_commands_tests.rs"]
mod commands_tests;
