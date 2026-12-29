//! A path a browser tool writes to inside the workspace (`browser.screenshot`'s `saveTo`, and
//! what saves a recording next): the checks that need no file system. The host resolves the
//! path against the real workspace folder and checks it stays inside
//! (`papote_plugin_host::workspace_target`).

use std::path::PathBuf;

/// The longest path a tool may name, in characters.
pub const MAX_SAVE_PATH: usize = 400;

/// `rel` as a relative path of plain names, checked: not empty, not absolute (no root, no drive,
/// no leading `/` or `\`), no `..` component, no `:` or NUL in a name, at most [`MAX_SAVE_PATH`]
/// characters, and ending in a file name whose extension is one of `extensions` (lower case,
/// without the dot; the name's case does not matter). `.` and empty components are dropped,
/// and `\` is read as `/`, so the result means the same on every system.
///
/// # Errors
/// The reason, worded for the agent that gave `field`.
pub fn check_relative(field: &str, rel: &str, extensions: &[&str]) -> Result<PathBuf, String> {
    let wanted = || {
        extensions
            .iter()
            .map(|e| format!(".{e}"))
            .collect::<Vec<_>>()
            .join(", ")
    };
    if rel.trim().is_empty() {
        return Err(format!("{field} is empty: give a path in the workspace"));
    }
    if rel.chars().count() > MAX_SAVE_PATH {
        return Err(format!("{field} is over {MAX_SAVE_PATH} characters"));
    }
    if rel.starts_with(['/', '\\']) {
        return Err(format!(
            "{field} must be relative to the workspace folder, not absolute"
        ));
    }
    let mut path = PathBuf::new();
    for name in rel
        .split(['/', '\\'])
        .filter(|n| !n.is_empty() && *n != ".")
    {
        if name == ".." {
            return Err(format!("{field} must not hold a `..` component"));
        }
        if name.contains([':', '\0']) {
            return Err(format!(
                "{field} must be relative to the workspace folder: {name:?} holds a `:` \
                 (a drive) or a NUL"
            ));
        }
        path.push(name);
    }
    let extension = path
        .extension()
        .and_then(|e| e.to_str())
        .map(str::to_ascii_lowercase);
    if path.file_name().is_none() || !extension.is_some_and(|e| extensions.contains(&e.as_str())) {
        return Err(format!(
            "{field} must be a file name ending in {}",
            wanted()
        ));
    }
    Ok(path)
}

#[cfg(test)]
mod tests {
    use super::*;

    const IMAGES: &[&str] = &["png", "jpg", "jpeg"];

    fn refused(rel: &str) -> String {
        check_relative("saveTo", rel, IMAGES).expect_err(rel)
    }

    #[test]
    fn a_relative_path_of_plain_names_is_kept() {
        let path = check_relative("saveTo", ".papote/qa/runs/1/login-error.PNG", IMAGES);
        assert_eq!(path, Ok(PathBuf::from(".papote/qa/runs/1/login-error.PNG")));
        let path = check_relative("saveTo", "./a\\\\b//c.jpeg", IMAGES);
        assert_eq!(path, Ok(PathBuf::from("a/b/c.jpeg")));
    }

    #[test]
    fn an_absolute_path_is_refused() {
        for rel in [
            "/etc/x.png",
            "\\x.png",
            "C:\\x.png",
            "C:x.png",
            "a/C:/x.png",
        ] {
            assert!(refused(rel).contains("relative"), "{rel}");
        }
    }

    #[test]
    fn a_parent_component_is_refused() {
        for rel in ["../x.png", "a/../x.png", "a\\..\\x.png", "a/.."] {
            assert!(refused(rel).contains("`..`"), "{rel}");
        }
    }

    #[test]
    fn an_empty_path_or_a_wrong_extension_is_refused() {
        assert!(refused("").contains("empty"));
        assert!(refused("  ").contains("empty"));
        assert!(refused("shot.gif").contains(".png, .jpg, .jpeg"));
        assert!(refused("shot").contains("ending in"));
        assert!(refused("dir/").contains("ending in"));
        assert!(refused(".png").contains("ending in"));
        assert!(refused(&format!("{}.png", "a".repeat(MAX_SAVE_PATH))).contains("over"));
    }
}
