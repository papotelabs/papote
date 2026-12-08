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
    let mut paths = listed_shells(sys).await;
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
        let candidate = candidate_for(&path, name, exe, platform, &mut names);
        if is_login {
            login_id = Some(candidate.profile.id.clone());
        }
        out.push(candidate);
    }
    (out, login_id)
}

/// The profile of the shell at `path`: its id is `name`, or `name:<exe>` when another shell
/// already took `name` (recorded in `names`); macOS shells are started as login shells.
fn candidate_for(
    path: &Path,
    name: String,
    exe: String,
    platform: Platform,
    names: &mut HashSet<String>,
) -> Candidate {
    let (id, display) = if names.insert(name.clone()) {
        (name.clone(), name)
    } else {
        (format!("{name}:{exe}"), format!("{name} ({exe})"))
    };
    let mut argv = vec![exe];
    if platform == Platform::MacOs {
        argv.push("-l".to_owned());
    }
    Candidate::new(id, display, "terminal", argv, path.to_path_buf())
}

/// The absolute paths on the lines of `/etc/shells`, in order.
async fn listed_shells(sys: &dyn System) -> Vec<PathBuf> {
    let Some(text) = sys.read_to_string(Path::new("/etc/shells")).await else {
        return Vec::new();
    };
    text.lines()
        .map(str::trim)
        .filter(|line| line.starts_with('/'))
        .map(PathBuf::from)
        .collect()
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
