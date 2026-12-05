//! Whether one path lies inside another, judged on the real paths rather than their text.
//!
//! The repository folder is published as it is, so a key kept in it or an export written into
//! it would be served to everyone. Comparing the text the person typed is not enough: a path
//! through `..` (`build/../repo/key.der`), a link, or another letter case on a system whose
//! folders ignore case all reach the same folder under another spelling.

use crate::Error;
use std::ffi::OsString;
use std::path::{Component, Path, PathBuf};

/// Whether `path` is `folder` or lies under it, after both are resolved by [`resolve`].
/// Letter case is ignored on Windows and macOS, whose usual file systems ignore it.
pub async fn is_inside(path: &Path, folder: &Path) -> Result<bool, Error> {
    let path = resolve(path).await?;
    let folder = resolve(folder).await?;
    let mut path = path.components();
    for want in folder.components() {
        match path.next() {
            Some(got) if same_component(got, want) => {}
            _ => return Ok(false),
        }
    }
    Ok(true)
}

/// The real, absolute form of `path`, which need not exist: its longest existing part is
/// canonicalized by the system (links followed, `..` taken back, the true letter case on
/// Windows), and the rest, which cannot hold links, is appended with `.` and `..` applied.
pub async fn resolve(path: &Path) -> Result<PathBuf, Error> {
    let mut existing = std::path::absolute(path).map_err(Error::io(path))?;
    let mut rest: Vec<OsString> = Vec::new();
    let mut real = loop {
        match tokio::fs::canonicalize(&existing).await {
            Ok(real) => break real,
            // Not there (or not readable): try the folder above, keeping this part for later.
            Err(_) => {
                let Some(last @ (Component::Normal(_) | Component::CurDir | Component::ParentDir)) =
                    existing.components().next_back()
                else {
                    // Only the root is left and it cannot be read: keep the path as given.
                    break existing;
                };
                let last = last.as_os_str().to_owned();
                if !existing.pop() {
                    break existing;
                }
                rest.push(last);
            }
        }
    };
    for part in rest.into_iter().rev() {
        match Path::new(&part).components().next() {
            Some(Component::ParentDir) => {
                real.pop();
            }
            Some(Component::CurDir) | None => {}
            Some(_) => real.push(part),
        }
    }
    Ok(real)
}

/// Whether two components name the same thing, ignoring case where the system does.
fn same_component(a: Component<'_>, b: Component<'_>) -> bool {
    if cfg!(any(windows, target_os = "macos")) {
        a.as_os_str().to_string_lossy().to_lowercase()
            == b.as_os_str().to_string_lossy().to_lowercase()
    } else {
        a == b
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn dot_dot_and_missing_parts_are_resolved() {
        let tmp = tempfile::tempdir().unwrap();
        let repo = tmp.path().join("repo");
        std::fs::create_dir_all(tmp.path().join("build")).unwrap();
        std::fs::create_dir_all(&repo).unwrap();
        let sneaky = tmp.path().join("build").join("..").join("repo").join("x");
        assert!(is_inside(&sneaky, &repo).await.unwrap());
        let gone = tmp.path().join("gone").join("..").join("repo").join("y");
        assert!(is_inside(&gone, &repo).await.unwrap());
        assert!(is_inside(&repo, &repo).await.unwrap());
        let beside = tmp.path().join("repository");
        assert!(!is_inside(&beside, &repo).await.unwrap());
        let out = repo.join("..").join("build");
        assert!(!is_inside(&out, &repo).await.unwrap());
    }

    #[cfg(windows)]
    #[tokio::test]
    async fn letter_case_is_ignored_on_windows() {
        let tmp = tempfile::tempdir().unwrap();
        let repo = tmp.path().join("repo");
        std::fs::create_dir_all(&repo).unwrap();
        let shouted = PathBuf::from(repo.to_string_lossy().to_uppercase()).join("x");
        assert!(is_inside(&shouted, &repo).await.unwrap());
        let missing = tmp.path().join("Later").join("Key.der");
        assert!(
            is_inside(&missing, &tmp.path().join("later"))
                .await
                .unwrap()
        );
    }
}
