//! The macOS and Linux rows: every usable line of `/etc/shells`, and `$SHELL`.

use super::{Candidate, Platform, ProfileId, System, path_str};
use std::collections::HashSet;
use std::path::{Path, PathBuf};

/// The shells of `/etc/shells` then `$SHELL` (when it is not one of them), and the id of the
/// profile that is `$SHELL`. Ids are the shell's file name (`zsh`); a second shell of the same
/// name gets `zsh:<path>`, so the first keeps the short id from one pass to the next.
pub(crate) async fn detect(
    sys: &dyn System,
    platform: Platform,
) -> (Vec<Candidate>, Option<ProfileId>) {
    let mut paths: Vec<PathBuf> = Vec::new();
    if let Some(text) = sys.read_to_string(Path::new("/etc/shells")).await {
        for line in text.lines() {
            let line = line.trim();
            if line.starts_with('/') {
                paths.push(PathBuf::from(line));
            }
        }
    }
    let login = sys
        .env_var("SHELL")
        .filter(|s| s.starts_with('/'))
        .map(PathBuf::from);
    if let Some(login) = &login {
        paths.push(login.clone());
    }

    let mut out: Vec<Candidate> = Vec::new();
    let mut names = HashSet::new();
    let mut seen = HashSet::new();
    let mut login_id = None;
    let login_key = match &login {
        Some(path) => Some(key(sys, path).await),
        None => None,
    };
    for path in paths {
        let Some(name) = usable_name(&path) else {
            continue;
        };
        if !sys.is_executable_file(&path).await {
            continue;
        }
        let path_key = key(sys, &path).await;
        let is_login = login_key.as_ref() == Some(&path_key);
        if !seen.insert(path_key) {
            continue;
        }
        let Some(exe) = path_str(&path) else {
            continue;
        };
        let id = if names.insert(name.clone()) {
            name.clone()
        } else {
            format!("{name}:{exe}")
        };
        let display = if id == name {
            name.clone()
        } else {
            format!("{name} ({exe})")
        };
        let mut argv = vec![exe];
        if platform == Platform::MacOs {
            argv.push("-l".to_owned());
        }
        let candidate = Candidate::new(id, display, "terminal", argv, path);
        if is_login {
            login_id = Some(candidate.profile.id.clone());
        }
        out.push(candidate);
    }
    (out, login_id)
}

/// The shell's file name, unless it is one that refuses logins (`nologin`, `false`).
fn usable_name(path: &Path) -> Option<String> {
    let name = path.file_name()?.to_str()?;
    (!matches!(name, "nologin" | "false")).then(|| name.to_owned())
}

async fn key(sys: &dyn System, path: &Path) -> PathBuf {
    sys.canonical(path)
        .await
        .unwrap_or_else(|| path.to_path_buf())
}
