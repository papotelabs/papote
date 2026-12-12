//! Gathering the [`Facts`] [`choose`] decides from, per OS.
//!
//! - **Windows** (verified on Windows 11 23H2, 2026-11-27): the default browser is the `ProgId`
//!   value of `HKCU\Software\Microsoft\Windows\Shell\Associations\UrlAssociations\http\UserChoice`
//!   (`ChromeHTML`, `MSEdgeHTM`, `FirefoxURL-308046B0AF4A39CB`); its program is the first word of
//!   the default value of `HKCR\<ProgId>\shell\open\command`
//!   (`"C:\…\chrome.exe" --single-argument %1`). Newer Windows 11 builds are reported to keep
//!   the current choice under `UserChoiceLatest` instead, which is read first when present
//!   (**not seen on this machine**). Edge and Chrome are found through `App Paths` (current user,
//!   then machine), then their usual folders.
//! - **Linux** (not tried): `xdg-settings get default-web-browser` gives a desktop file
//!   (`google-chrome.desktop`) whose name is looked up as a command on `PATH`.
//! - **macOS** (not tried): the default browser is **not read yet** (it lives in a binary
//!   LaunchServices property list); Edge or Chrome in `/Applications` is used.

use crate::BrowserError;
#[cfg(not(target_os = "macos"))]
use crate::choose::DefaultBrowser;
use crate::choose::{Choice, DefaultLookup, Facts, choose};
use std::path::{Path, PathBuf};

/// Finds the engine to start: gathers the [`Facts`] and [`choose`]s. With `setting` given the
/// default browser is not read.
pub async fn find(setting: Option<PathBuf>) -> Result<Choice, BrowserError> {
    choose(&facts(setting).await?)
}

/// The facts of this machine. Registry and file reads run off the async threads; a lookup
/// that could not run is an error.
pub async fn facts(setting: Option<PathBuf>) -> Result<Facts, BrowserError> {
    let default = if setting.is_some() {
        DefaultLookup::Unknown("not read: the `browser` setting is used".to_owned())
    } else {
        default_browser().await
    };
    let gathered = tokio::task::spawn_blocking(move || {
        let setting_exists = setting.as_deref().is_some_and(Path::is_file);
        Facts {
            setting,
            setting_exists,
            default,
            edge: installed_edge(),
            chrome: installed_chrome(),
        }
    })
    .await;
    gathered_or_failed(gathered)
}

/// The facts gathered, or why they could not be: never facts without the `browser` setting in
/// its place, which would start another browser than the one the person named.
fn gathered_or_failed(
    gathered: Result<Facts, tokio::task::JoinError>,
) -> Result<Facts, BrowserError> {
    gathered.map_err(|e| BrowserError::Lookup(e.to_string()))
}

/// The program a registered command line starts: the quoted first word, else everything up to
/// and including `.exe`, else the first word. `None` for an empty command.
// Only Windows registers command lines; the tests run it everywhere.
#[cfg_attr(not(windows), allow(dead_code))]
pub(crate) fn program_of_command(command: &str) -> Option<PathBuf> {
    let command = command.trim();
    if let Some(rest) = command.strip_prefix('"') {
        let end = rest.find('"')?;
        return Some(PathBuf::from(&rest[..end])).filter(|p| !p.as_os_str().is_empty());
    }
    if let Some(at) = command.to_ascii_lowercase().find(".exe") {
        return Some(PathBuf::from(&command[..at + 4]));
    }
    command.split_whitespace().next().map(PathBuf::from)
}

/// The first of `candidates` that is a file.
fn first_file(candidates: impl IntoIterator<Item = PathBuf>) -> Option<PathBuf> {
    candidates.into_iter().find(|p| p.is_file())
}

#[cfg(windows)]
mod os {
    use super::{DefaultBrowser, DefaultLookup, first_file, program_of_command};
    use std::path::PathBuf;
    use windows_registry::{CLASSES_ROOT, CURRENT_USER, LOCAL_MACHINE};

    const HTTP: &str = r"Software\Microsoft\Windows\Shell\Associations\UrlAssociations\http";

    /// The `ProgId` of the `http` association: `UserChoiceLatest` first (newer builds), then
    /// `UserChoice`.
    fn prog_id() -> Option<String> {
        [
            format!(r"{HTTP}\UserChoiceLatest\ProgId"),
            format!(r"{HTTP}\UserChoiceLatest"),
            format!(r"{HTTP}\UserChoice"),
        ]
        .iter()
        .find_map(|key| {
            CURRENT_USER
                .open(key)
                .ok()?
                .get_string("ProgId")
                .ok()
                .filter(|id| !id.trim().is_empty())
        })
    }

    pub(super) fn default_browser() -> DefaultLookup {
        let Some(id) = prog_id() else {
            return DefaultLookup::Unknown(format!(r"no ProgId under HKCU\{HTTP}\UserChoice"));
        };
        let program = CLASSES_ROOT
            .open(format!(r"{id}\shell\open\command"))
            .ok()
            .and_then(|key| key.get_string("").ok())
            .and_then(|command| program_of_command(&command))
            .filter(|p| p.is_file());
        DefaultLookup::Found(DefaultBrowser { id, program })
    }

    /// `exe` from `App Paths` (current user, then machine), else the first of `folders`
    /// (each joined to environment variable's value) that holds it.
    fn installed(exe: &str, folders: &[(&str, &str)]) -> Option<PathBuf> {
        let key = format!(r"Software\Microsoft\Windows\CurrentVersion\App Paths\{exe}");
        let registered = [CURRENT_USER, LOCAL_MACHINE]
            .into_iter()
            .filter_map(|root| {
                let value = root.open(&key).ok()?.get_string("").ok()?;
                program_of_command(&value)
            });
        let usual = folders.iter().filter_map(|(var, folder)| {
            let base = std::env::var_os(var)?;
            Some(PathBuf::from(base).join(folder).join(exe))
        });
        first_file(registered.chain(usual).collect::<Vec<_>>())
    }

    pub(super) fn edge() -> Option<PathBuf> {
        installed(
            "msedge.exe",
            &[
                ("ProgramFiles(x86)", r"Microsoft\Edge\Application"),
                ("ProgramFiles", r"Microsoft\Edge\Application"),
                ("LOCALAPPDATA", r"Microsoft\Edge\Application"),
            ],
        )
    }

    pub(super) fn chrome() -> Option<PathBuf> {
        installed(
            "chrome.exe",
            &[
                ("ProgramFiles", r"Google\Chrome\Application"),
                ("ProgramFiles(x86)", r"Google\Chrome\Application"),
                ("LOCALAPPDATA", r"Google\Chrome\Application"),
            ],
        )
    }
}

#[cfg(target_os = "macos")]
mod os {
    use super::{DefaultLookup, first_file};
    use std::path::PathBuf;

    pub(super) fn default_browser() -> DefaultLookup {
        DefaultLookup::Unknown("reading the default browser is not built on macOS yet".to_owned())
    }

    fn app(bundle: &str, program: &str) -> Option<PathBuf> {
        let tail = format!("{bundle}.app/Contents/MacOS/{program}");
        let home = std::env::var_os("HOME").map(|h| PathBuf::from(h).join("Applications"));
        first_file(
            [Some(PathBuf::from("/Applications")), home]
                .into_iter()
                .flatten()
                .map(|dir| dir.join(&tail)),
        )
    }

    pub(super) fn edge() -> Option<PathBuf> {
        app("Microsoft Edge", "Microsoft Edge")
    }

    pub(super) fn chrome() -> Option<PathBuf> {
        app("Google Chrome", "Google Chrome")
    }
}

#[cfg(all(unix, not(target_os = "macos")))]
mod os {
    use super::first_file;
    use std::path::PathBuf;

    /// `name` found as a command on `PATH`.
    pub(super) fn on_path(name: &str) -> Option<PathBuf> {
        let path = std::env::var_os("PATH")?;
        first_file(std::env::split_paths(&path).map(|dir| dir.join(name)))
    }

    pub(super) fn edge() -> Option<PathBuf> {
        ["microsoft-edge", "microsoft-edge-stable"]
            .into_iter()
            .find_map(on_path)
    }

    pub(super) fn chrome() -> Option<PathBuf> {
        ["google-chrome", "google-chrome-stable"]
            .into_iter()
            .find_map(on_path)
    }
}

#[cfg(windows)]
async fn default_browser() -> DefaultLookup {
    tokio::task::spawn_blocking(os::default_browser)
        .await
        .unwrap_or_else(|e| DefaultLookup::Unknown(format!("the lookup failed: {e}")))
}

#[cfg(target_os = "macos")]
async fn default_browser() -> DefaultLookup {
    os::default_browser()
}

#[cfg(all(unix, not(target_os = "macos")))]
async fn default_browser() -> DefaultLookup {
    use papote_process::{Limits, Spec, run};
    use std::time::Duration;
    let spec = Spec::new("xdg-settings").args(["get", "default-web-browser"]);
    let limits = Limits {
        timeout: Duration::from_secs(5),
        max_output: 4096,
    };
    let finished = match run(&spec, limits).await {
        Ok(f) if f.status.is_some_and(|s| s.success()) => f,
        Ok(_) => return DefaultLookup::Unknown("xdg-settings gave no default".to_owned()),
        Err(e) => return DefaultLookup::Unknown(e.to_string()),
    };
    let id = String::from_utf8_lossy(&finished.stdout).trim().to_owned();
    if id.is_empty() {
        return DefaultLookup::Unknown("xdg-settings gave no default".to_owned());
    }
    let command = id.strip_suffix(".desktop").unwrap_or(&id).to_owned();
    let program = tokio::task::spawn_blocking(move || os::on_path(&command))
        .await
        .ok()
        .flatten();
    DefaultLookup::Found(DefaultBrowser { id, program })
}

#[cfg(not(any(windows, unix)))]
async fn default_browser() -> DefaultLookup {
    DefaultLookup::Unknown("reading the default browser is not built on this OS".to_owned())
}

#[cfg(any(windows, unix))]
fn installed_edge() -> Option<PathBuf> {
    os::edge()
}

#[cfg(any(windows, unix))]
fn installed_chrome() -> Option<PathBuf> {
    os::chrome()
}

#[cfg(not(any(windows, unix)))]
fn installed_edge() -> Option<PathBuf> {
    None
}

#[cfg(not(any(windows, unix)))]
fn installed_chrome() -> Option<PathBuf> {
    None
}

#[cfg(test)]
mod failed_lookup_tests {
    use super::*;

    #[tokio::test]
    async fn a_lookup_that_could_not_run_is_an_error_not_facts_without_the_setting() {
        let crashed =
            tokio::task::spawn_blocking(|| -> Facts { panic!("the lookup crashed") }).await;
        let answer = gathered_or_failed(crashed);
        assert!(
            matches!(&answer, Err(BrowserError::Lookup(why)) if why.contains("panicked")),
            "{answer:?}"
        );
    }
}
