//! Which Papote this is: the installed release, or a development build (`debug_assertions`)
//! started from inside it (`cargo tauri dev`, `shell/scripts/papote-app-dev.mjs`).
//!
//! The person develops Papote from inside Papote, so both run at once. Everything the two would
//! otherwise share by name is told apart here:
//!
//! - **Identifier.** A dev build runs under [`DEV_IDENTIFIER`] (set on the context before the
//!   app is built, [`apply`]). The single-instance plugin names its mutex and window after it,
//!   so each flavour stays single-instance on its own and neither turns the other away; and
//!   Tauri puts the WebView2 user-data folder under it (`%LOCALAPPDATA%\app.papote.dev`), so the
//!   two webviews never share a browser process or its storage.
//! - **Data and logs** stay where a dev build always kept them, beside the release's
//!   (`<app data>\app.papote\dev`, `<app log>\app.papote\…\dev`): [`release_path`] maps the
//!   dev identifier's folders back to the release's, and the caller adds the `dev` subfolder.
//! - **Window.** Its title ([`Flavour::title`]) and, on Windows, its AppUserModelID
//!   ([`Flavour::app_user_model_id`]) differ, so Alt-Tab and the taskbar keep them apart; and
//!   its icon: build.rs embeds `icons/icon-dev.ico` as a debug exe's icon, which `window_icon`
//!   loads, and the AppUserModelID's `IconUri` names its PNG for the dev build's toasts.

use serde::Serialize;
use std::path::{Component, Path, PathBuf};
use ts_rs::TS;

/// The release's identifier, `identifier` of tauri.conf.json (a test holds them equal).
pub(crate) const RELEASE_IDENTIFIER: &str = "app.papote";

/// The identifier of a dev build: the release's `app.papote` (tauri.conf.json) with `.dev`.
/// Also the dev build's AppUserModelID, so its desktop notifications name the same app as its
/// taskbar button.
pub(crate) const DEV_IDENTIFIER: &str = "app.papote.dev";

/// Which Papote runs; `app_flavour` gives it to the shell, which marks a dev build.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "kebab-case")]
#[ts(export)]
pub enum Flavour {
    /// A release build: the installed Papote.
    Release,
    /// A debug build, run beside the installed Papote.
    Dev,
}

impl Flavour {
    /// The flavour of this binary: [`Flavour::Dev`] when built with `debug_assertions`.
    pub(crate) const fn current() -> Self {
        if cfg!(debug_assertions) {
            Flavour::Dev
        } else {
            Flavour::Release
        }
    }

    /// The main window's title, which the taskbar's tooltip and Alt-Tab show.
    pub(crate) const fn title(self) -> &'static str {
        match self {
            Flavour::Release => "Papote",
            Flavour::Dev => "Papote (dev)",
        }
    }

    /// Whether this flavour takes system-wide keys. Only the release does: a key is held by one
    /// program at a time and the two flavours run side by side, so the installed Papote keeps
    /// them and a dev build gives them up quietly (wiki: Backend design › Two flavours side by
    /// side), whichever started first.
    pub(crate) const fn takes_system_keys(self) -> bool {
        matches!(self, Flavour::Release)
    }

    /// The AppUserModelID the process takes, when it must set one: a release keeps the one its
    /// Start-menu shortcut gives it (the installer's, the identifier); a dev build takes its own,
    /// so the taskbar does not group its window under the installed Papote's button.
    #[cfg(any(windows, test))]
    pub(crate) const fn app_user_model_id(self) -> Option<&'static str> {
        match self {
            Flavour::Release => None,
            Flavour::Dev => Some(DEV_IDENTIFIER),
        }
    }
}

/// Sets this process up as [`Flavour::current`]: its identifier on `config` and, on Windows,
/// its AppUserModelID. Must run before the app is built; a failure to set the AppUserModelID is
/// logged, and the app runs on, grouped with the installed Papote on the taskbar.
pub(crate) fn prepare(config: &mut tauri::Config) {
    let flavour = Flavour::current();
    apply(config, flavour);
    #[cfg(windows)]
    for step in [set_app_user_model_id, register_app_user_model_id] {
        if let Err(e) = step(flavour) {
            eprintln!("papote-app: {e}");
        }
    }
}

/// `folder`, derived by Tauri from the running identifier, as this build keeps it: a dev
/// build's data and logs stay where they always were, beside the release's (the caller adds the
/// `dev` subfolder). A release's folder is unchanged.
pub(crate) fn release_folder(folder: PathBuf) -> PathBuf {
    match Flavour::current() {
        Flavour::Release => folder,
        Flavour::Dev => release_path(&folder, DEV_IDENTIFIER, RELEASE_IDENTIFIER),
    }
}

/// Puts this flavour's identifier on the app's configuration. Must run before the app is built:
/// the single-instance plugin reads it in its setup, before any other plugin or window.
pub(crate) fn apply(config: &mut tauri::Config, flavour: Flavour) {
    if flavour == Flavour::Dev {
        config.identifier = DEV_IDENTIFIER.to_owned();
    }
}

/// `path` (a folder Tauri derived from the running identifier `running`) with that identifier's
/// component replaced by `release`: where a dev build keeps its data and logs, as before it had
/// an identifier of its own. A path without that component is returned unchanged.
pub(crate) fn release_path(path: &Path, running: &str, release: &str) -> PathBuf {
    path.components()
        .map(|c| match c {
            Component::Normal(name) if name == running => Path::new(release).to_path_buf(),
            other => Path::new(other.as_os_str()).to_path_buf(),
        })
        .collect()
}

/// Which Papote this is, for the shell's dev marker. Granted to the main window by the
/// capability; it asks nothing of the window, as the flavour is no secret.
#[tauri::command]
pub fn app_flavour() -> Flavour {
    Flavour::current()
}

/// Gives the process [`Flavour::app_user_model_id`], when it has one. Must run before the first
/// window is created: Windows reads it then to choose the taskbar button.
#[cfg(windows)]
#[allow(unsafe_code)] // reason: a Win32 call; neither tauri nor tao sets the AppUserModelID.
pub(crate) fn set_app_user_model_id(flavour: Flavour) -> Result<(), String> {
    use windows::Win32::UI::Shell::SetCurrentProcessExplicitAppUserModelID;
    use windows::core::HSTRING;
    let Some(id) = flavour.app_user_model_id() else {
        return Ok(());
    };
    // SAFETY: the HSTRING lives across the call, which copies the string.
    unsafe { SetCurrentProcessExplicitAppUserModelID(&HSTRING::from(id)) }
        .map_err(|e| format!("setting the AppUserModelID {id}: {e}"))
}

/// Registers [`Flavour::app_user_model_id`] for the current user, with its title as the name
/// Windows shows on its notifications and the dev icon as their `IconUri`. The notification
/// plugin sends a dev build's toasts under its identifier, [`DEV_IDENTIFIER`]; no installer made
/// a shortcut for it, and Windows drops toasts of an id it does not know. A release has nothing
/// to register: its installer did. Without the icon file the name is still registered.
#[cfg(windows)]
pub(crate) fn register_app_user_model_id(flavour: Flavour) -> Result<(), String> {
    let Some(id) = flavour.app_user_model_id() else {
        return Ok(());
    };
    let path = format!(r"Software\Classes\AppUserModelId\{id}");
    let key = windows_registry::CURRENT_USER
        .create(&path)
        .and_then(|key| key.set_string("DisplayName", flavour.title()).map(|()| key))
        .map_err(|e| format!("registering the AppUserModelID {id}: {e}"))?;
    let icon = write_dev_icon(id)?;
    key.set_string("IconUri", icon.to_string_lossy().as_ref())
        .map_err(|e| format!("registering the icon of the AppUserModelID {id}: {e}"))
}

/// The dev icon (`icons/icon-dev.png`, 256 px), embedded only in a dev build.
#[cfg(all(windows, debug_assertions))]
const DEV_ICON_PNG: &[u8] = include_bytes!("../icons/icon-dev.png");
/// A release has no dev icon: its AppUserModelID is the installer's, so this is never written.
#[cfg(all(windows, not(debug_assertions)))]
const DEV_ICON_PNG: &[u8] = &[];

/// Writes the dev icon where its `IconUri` names it, `%LOCALAPPDATA%\<id>\icon-dev.png` (the
/// folder of the dev build's WebView2 data), rather than naming the source tree's file: a dev
/// build may run from a worktree that is deleted later. Rewritten only when it differs.
#[cfg(windows)]
fn write_dev_icon(id: &str) -> Result<PathBuf, String> {
    let local = std::env::var_os("LOCALAPPDATA").ok_or("LOCALAPPDATA is not set")?;
    let folder = Path::new(&local).join(id);
    let file = folder.join("icon-dev.png");
    if std::fs::read(&file).ok().as_deref() != Some(DEV_ICON_PNG) {
        std::fs::create_dir_all(&folder)
            .and_then(|()| std::fs::write(&file, DEV_ICON_PNG))
            .map_err(|e| format!("writing the dev icon {}: {e}", file.display()))?;
    }
    Ok(file)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_release_identifier_is_the_one_tauri_conf_json_names() {
        let conf: serde_json::Value =
            serde_json::from_str(include_str!("../tauri.conf.json")).unwrap_or_default();
        assert_eq!(conf["identifier"].as_str(), Some(RELEASE_IDENTIFIER));
        assert_eq!(DEV_IDENTIFIER, format!("{RELEASE_IDENTIFIER}.dev"));
    }

    #[test]
    fn a_dev_build_runs_under_its_own_identifier_and_a_release_keeps_its_own() {
        let mut config = tauri::Config {
            identifier: "app.papote".to_owned(),
            ..Default::default()
        };
        apply(&mut config, Flavour::Release);
        assert_eq!(config.identifier, "app.papote");
        apply(&mut config, Flavour::Dev);
        assert_eq!(config.identifier, DEV_IDENTIFIER);
    }

    #[test]
    fn only_the_release_takes_system_wide_keys() {
        assert!(Flavour::Release.takes_system_keys());
        assert!(!Flavour::Dev.takes_system_keys());
    }

    #[test]
    fn the_title_and_taskbar_id_tell_the_flavours_apart() {
        assert_eq!(Flavour::Release.title(), "Papote");
        assert_eq!(Flavour::Dev.title(), "Papote (dev)");
        assert_eq!(Flavour::Release.app_user_model_id(), None);
        assert_eq!(Flavour::Dev.app_user_model_id(), Some("app.papote.dev"));
    }

    #[test]
    fn this_test_binary_is_the_dev_flavour_exactly_when_built_for_debug() {
        let expected = if cfg!(debug_assertions) {
            Flavour::Dev
        } else {
            Flavour::Release
        };
        assert_eq!(app_flavour(), expected);
    }

    #[test]
    fn the_flavour_reaches_the_shell_as_a_word() {
        assert_eq!(
            serde_json::to_string(&Flavour::Release).ok().as_deref(),
            Some("\"release\"")
        );
        assert_eq!(
            serde_json::to_string(&Flavour::Dev).ok().as_deref(),
            Some("\"dev\"")
        );
    }

    #[test]
    fn dev_folders_map_back_to_the_release_identifier() {
        let roaming = Path::new("C:/Users/me/AppData/Roaming/app.papote.dev");
        assert_eq!(
            release_path(roaming, DEV_IDENTIFIER, RELEASE_IDENTIFIER),
            Path::new("C:/Users/me/AppData/Roaming/app.papote")
        );
        let logs = Path::new("C:/Users/me/AppData/Local/app.papote.dev/logs");
        assert_eq!(
            release_path(logs, DEV_IDENTIFIER, RELEASE_IDENTIFIER),
            Path::new("C:/Users/me/AppData/Local/app.papote/logs")
        );
    }

    #[test]
    fn a_folder_without_the_identifier_is_left_alone() {
        let other = Path::new("/home/me/.local/share/app.papote.devtools/x");
        assert_eq!(
            release_path(other, DEV_IDENTIFIER, RELEASE_IDENTIFIER),
            other
        );
    }
}
