//! Papote-wide settings of this computer ([`papote_core::general`]), as the server keeps them:
//! `general.json` in its data folder, written beside and renamed over as `experimental.json`
//! is, and the value in memory that `general.get`, `papote.create_workspace` and the engine's
//! auto title read.

use papote_core::general::{
    self, DEFAULT_FOLDER_NAME, FILE_NAME, GeneralSetParams, GeneralSettings, GeneralSettingsView,
    GeneralSource,
};
use std::path::{Path, PathBuf};
use std::sync::RwLock;

/// The settings of this server, shared by its methods, its workspace folders and its engine.
#[derive(Debug)]
pub struct General {
    /// The file; `None` keeps them in memory only (tests, a server without a data folder).
    path: Option<PathBuf>,
    /// The person's home folder, which the default "New workspaces go in" is under.
    home: Option<PathBuf>,
    /// Why the file could not be read at load; every change is then refused, so the defaults
    /// never overwrite the person's settings.
    unreadable: Option<String>,
    /// Held from writing the file to keeping the value: the last written is the one kept.
    saving: tokio::sync::Mutex<()>,
    settings: RwLock<GeneralSettings>,
}

impl Default for General {
    /// The defaults, in memory, under this process's home folder.
    fn default() -> Self {
        Self::in_memory(GeneralSettings::default(), home_folder())
    }
}

impl General {
    /// `settings`, never saved, the defaults under `home`.
    pub fn in_memory(settings: GeneralSettings, home: Option<PathBuf>) -> Self {
        Self {
            path: None,
            home,
            unreadable: None,
            saving: tokio::sync::Mutex::new(()),
            settings: RwLock::new(settings),
        }
    }

    /// Reads `general.json` in `data_dir`. Blocking. The defaults when the file is missing;
    /// the defaults too, with the warning returned to log, when it cannot be parsed (it is
    /// moved aside first). When it cannot be read, the defaults are kept in memory, the
    /// warning is returned, and every change is refused so the file is never overwritten.
    pub fn load(data_dir: &Path) -> (Self, Option<String>) {
        let path = data_dir.join(FILE_NAME);
        let (settings, warning, unreadable) =
            match crate::atomic_file::read_or_default(&path, general::parse) {
                Ok((settings, warning)) => (settings, warning, None),
                Err(why) => (GeneralSettings::default(), Some(why.clone()), Some(why)),
            };
        let this = Self {
            path: Some(path),
            unreadable,
            ..Self::in_memory(settings, home_folder())
        };
        (this, warning)
    }

    /// The settings as saved now.
    pub fn settings(&self) -> GeneralSettings {
        self.settings
            .read()
            .map(|s| s.clone())
            .unwrap_or_else(|poisoned| poisoned.into_inner().clone())
    }

    /// The settings now, with their defaults.
    pub fn view(&self) -> GeneralSettingsView {
        let default_folder = self
            .home
            .as_ref()
            .map(|h| h.join(DEFAULT_FOLDER_NAME).display().to_string());
        self.settings().view(default_folder)
    }

    /// Saves `settings`: written to the file first, then kept. Answers the views before and
    /// after, both read under the lock that orders the changes, so two at once never both see
    /// the other's value as theirs; nothing changes when the file cannot be written.
    pub async fn set(
        &self,
        settings: GeneralSettings,
    ) -> Result<(GeneralSettingsView, GeneralSettingsView), String> {
        let _saving = self.saving.lock().await;
        self.write_and_keep(settings).await
    }

    /// Saves the settings with `patch` applied ([`GeneralSettings::patched`]), as
    /// [`General::set`] does. The settings patched are read under the same lock, so two
    /// patches at once both stand.
    pub async fn patch(
        &self,
        patch: &GeneralSetParams,
    ) -> Result<(GeneralSettingsView, GeneralSettingsView), String> {
        let _saving = self.saving.lock().await;
        self.write_and_keep(self.settings().patched(patch)).await
    }

    /// Writes then keeps `settings`; the caller holds `saving`.
    async fn write_and_keep(
        &self,
        settings: GeneralSettings,
    ) -> Result<(GeneralSettingsView, GeneralSettingsView), String> {
        let before = self.view();
        if let Some(why) = &self.unreadable {
            return Err(format!("{FILE_NAME} was not changed: {why}"));
        }
        if let Some(path) = self.path.clone() {
            let text = general::to_text(&settings);
            tokio::task::spawn_blocking(move || save(&path, &text))
                .await
                .map_err(|e| format!("{FILE_NAME} could not be written: {e}"))??;
        }
        match self.settings.write() {
            Ok(mut kept) => *kept = settings,
            Err(poisoned) => *poisoned.into_inner() = settings,
        }
        Ok((before, self.view()))
    }
}

/// The engine reads the auto title's settings here at each use: a change counts from the next
/// conversation.
impl GeneralSource for General {
    fn general(&self) -> GeneralSettings {
        self.settings()
    }
}

/// The person's home folder: `USERPROFILE` on Windows, `HOME` elsewhere; `None` when unset or
/// not absolute.
pub fn home_folder() -> Option<PathBuf> {
    let var = if cfg!(windows) { "USERPROFILE" } else { "HOME" };
    std::env::var_os(var)
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
}

/// Writes `text` as the whole of `path`, its folder made first ([`crate::atomic_file`]).
pub(crate) fn save(path: &Path, text: &str) -> Result<(), String> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)
            .map_err(|e| format!("{} could not be created: {e}", dir.display()))?;
    }
    crate::atomic_file::write(path, text.as_bytes())
        .map_err(|e| format!("{} could not be written: {e}", path.display()))
}

#[cfg(test)]
mod tests {
    // Test helpers panic on a broken setup: that is a failing test.
    #![allow(clippy::unwrap_used)]

    use super::*;

    #[test]
    fn the_default_folder_is_papote_under_the_home_folder() {
        let home = std::env::temp_dir();
        let general = General::in_memory(GeneralSettings::default(), Some(home.clone()));
        let view = general.view();
        assert_eq!(view.new_workspaces_folder, None);
        assert_eq!(
            view.new_workspaces_folder_now(),
            Some(home.join("Papote").display().to_string().as_str())
        );
    }

    #[tokio::test]
    async fn a_setting_is_saved_and_read_back_and_a_damaged_file_warns() {
        let tmp = tempfile::tempdir().unwrap();
        let (general, warning) = General::load(tmp.path());
        assert_eq!(warning, None);
        let folder = tmp.path().join("ws").display().to_string();
        let (before, view) = general
            .set(GeneralSettings {
                new_workspaces_folder: Some(folder.clone()),
                ..Default::default()
            })
            .await
            .unwrap();
        assert_eq!(before.new_workspaces_folder, None);
        assert_eq!(view.new_workspaces_folder.as_deref(), Some(folder.as_str()));
        let (again, warning) = General::load(tmp.path());
        assert_eq!(
            (again.view().new_workspaces_folder, warning),
            (Some(folder.clone()), None)
        );

        // A patch keeps what it does not name, and the engine reads the same value.
        let off = GeneralSetParams {
            auto_title: Some(Some(false)),
            ..Default::default()
        };
        let (before, view) = again.patch(&off).await.unwrap();
        assert!(before.auto_title && !view.auto_title);
        assert_eq!(view.new_workspaces_folder.as_deref(), Some(folder.as_str()));
        assert!(!again.general().auto_title_on());
        let (reread, _) = General::load(tmp.path());
        assert_eq!(reread.view(), view);

        std::fs::write(tmp.path().join(FILE_NAME), "{ newWorkspacesFolder").unwrap();
        let (damaged, warning) = General::load(tmp.path());
        assert_eq!(damaged.view().new_workspaces_folder, None);
        assert!(warning.unwrap().contains(FILE_NAME));
        // The damaged file was moved aside, so the next change does not destroy it.
        assert!(!tmp.path().join(FILE_NAME).exists());
    }

    #[tokio::test]
    async fn a_file_that_cannot_be_read_is_never_overwritten_by_a_change() {
        let tmp = tempfile::tempdir().unwrap();
        // A folder named as the file: reading it fails, but not with "not found".
        std::fs::create_dir(tmp.path().join(FILE_NAME)).unwrap();
        let (general, warning) = General::load(tmp.path());
        assert!(warning.unwrap().contains("could not be read"));
        let err = general.set(GeneralSettings::default()).await.unwrap_err();
        assert!(err.contains("was not changed"));
        assert!(tmp.path().join(FILE_NAME).is_dir());
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
    async fn changes_at_once_each_see_the_one_before_them() {
        let general = std::sync::Arc::new(General::in_memory(GeneralSettings::default(), None));
        let sets: Vec<_> = (0..16)
            .map(|i| {
                let general = general.clone();
                let settings = GeneralSettings {
                    new_workspaces_folder: Some(format!("/f{i}")),
                    ..Default::default()
                };
                tokio::spawn(async move { general.set(settings).await.unwrap() })
            })
            .collect();
        let mut pairs = Vec::new();
        for set in sets {
            let (before, after) = set.await.unwrap();
            pairs.push((before.new_workspaces_folder, after.new_workspaces_folder));
        }
        // One chain from the default: each change's "before" is the change made just before it,
        // so a change and the one it follows never both look like "nothing changed".
        let mut at = None;
        for _ in 0..pairs.len() {
            let next = pairs.iter().position(|(before, _)| *before == at).unwrap();
            at = pairs.swap_remove(next).1;
        }
        assert!(pairs.is_empty());
    }
}
