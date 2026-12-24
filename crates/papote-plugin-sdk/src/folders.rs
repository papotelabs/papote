//! Where a tool call's working folder is in the workspace folder. The core names both on every
//! tool call ([`WORKING_FOLDER_META`](crate::WORKING_FOLDER_META) and
//! [`WORKSPACE_FOLDER_META`](crate::WORKSPACE_FOLDER_META)), absolute host paths displayed alike;
//! a sandboxed component reaches the workspace folder only as its root, so it places the one in
//! the other from those two strings, with no file system: [`names_within`].

/// An absolute path: Windows' or not, its root (`C:`, `\\` or `/`), its names (`.` left out).
struct Absolute {
    windows: bool,
    root: String,
    names: Vec<String>,
}

/// `path` cut into an [`Absolute`]; `None` when it is not absolute, an error when it holds `..`.
fn absolute(path: &str) -> Result<Option<Absolute>, String> {
    let path = match path.strip_prefix(r"\\?\UNC\") {
        Some(share) => format!(r"\\{share}"),
        None => path.strip_prefix(r"\\?\").unwrap_or(path).to_owned(),
    };
    let b = path.as_bytes();
    let (windows, root, rest) = if b.len() >= 3
        && b[0].is_ascii_alphabetic()
        && b[1] == b':'
        && matches!(b[2], b'\\' | b'/')
    {
        (true, path[..2].to_ascii_uppercase(), &path[3..])
    } else if path.starts_with(r"\\") || path.starts_with("//") {
        (true, r"\\".to_owned(), &path[2..])
    } else if let Some(rest) = path.strip_prefix('/') {
        (false, "/".to_owned(), rest)
    } else {
        return Ok(None);
    };
    let seps: &[char] = if windows { &['/', '\\'] } else { &['/'] };
    let names: Vec<String> = rest
        .split(seps)
        .filter(|n| !n.is_empty() && *n != ".")
        .map(str::to_owned)
        .collect();
    if names.iter().any(|n| n == "..") {
        return Err(format!("{path} climbs with .."));
    }
    Ok(Some(Absolute {
        windows,
        root,
        names,
    }))
}

/// The names that lead from the workspace folder `workspace` to the working folder `working`:
/// `None` when they are the same folder. On Windows (a drive or a network root) the names are
/// compared ignoring case and `/` and `\` are both separators; elsewhere only `/` is, and case
/// counts. Refused: a path that is not absolute, climbs with `..`, or is not the workspace folder
/// or inside it. The names are not checked further: what a plugin accepts as a folder is its own.
pub fn names_within(workspace: &str, working: &str) -> Result<Option<Vec<String>>, String> {
    let ws = absolute(workspace)?
        .ok_or_else(|| format!("the workspace folder {workspace} is not an absolute path"))?;
    let wf = absolute(working)?
        .ok_or_else(|| format!("the working folder {working} is not an absolute path"))?;
    let same = |a: &str, b: &str| {
        if ws.windows {
            a.to_lowercase() == b.to_lowercase()
        } else {
            a == b
        }
    };
    let inside = ws.windows == wf.windows
        && same(&ws.root, &wf.root)
        && wf.names.len() >= ws.names.len()
        && ws.names.iter().zip(&wf.names).all(|(a, b)| same(a, b));
    if !inside {
        return Err(format!(
            "the working folder {working} is not inside the workspace folder {workspace}"
        ));
    }
    let rest = &wf.names[ws.names.len()..];
    Ok((!rest.is_empty()).then(|| rest.to_vec()))
}

#[cfg(test)]
mod tests {
    use super::names_within;

    fn inside(names: &[&str]) -> Result<Option<Vec<String>>, String> {
        Ok(Some(names.iter().map(|n| (*n).to_owned()).collect()))
    }

    #[test]
    fn unix_paths_compare_with_case_and_slashes_only() {
        assert_eq!(names_within("/ws", "/ws"), Ok(None));
        assert_eq!(names_within("/ws/", "/ws/./"), Ok(None));
        assert_eq!(
            names_within("/ws", "/ws/.papote/work/a"),
            inside(&[".papote", "work", "a"])
        );
        assert_eq!(names_within("/", "/x"), inside(&["x"]));
        assert!(names_within("/ws", "/WS/.papote").is_err());
        assert!(
            names_within("/ws", r"/ws\.papote").is_err(),
            "a backslash is no separator on Unix"
        );
    }

    #[test]
    fn windows_paths_ignore_case_and_take_both_separators() {
        assert_eq!(
            names_within(r"C:\ws", r"C:\ws\.papote\work\a"),
            inside(&[".papote", "work", "a"])
        );
        assert_eq!(
            names_within(r"C:\ws", "c:/WS/.papote/work/a"),
            inside(&[".papote", "work", "a"])
        );
        assert_eq!(names_within(r"C:\ws", "c:/WS/"), Ok(None));
        assert_eq!(
            names_within(r"\\?\C:\ws", r"C:\ws\.papote\work\a"),
            inside(&[".papote", "work", "a"])
        );
        assert_eq!(
            names_within(r"\\?\UNC\srv\sh\ws", r"\\srv\SH\ws\.papote\w"),
            inside(&[".papote", "w"])
        );
    }

    #[test]
    fn a_folder_elsewhere_or_a_path_that_is_not_absolute_or_climbs_is_refused() {
        for (ws, wf) in [
            ("/ws", "/other/.papote"),
            ("/ws", "/wsx/a"),
            ("/ws/a", "/ws"),
            ("/ws", r"C:\ws"),
            (r"C:\ws", "/ws"),
            (r"C:\ws", r"D:\ws"),
            ("/ws", "relative/dir"),
            ("ws", "/ws"),
            ("/ws", "/ws/.papote/../.."),
        ] {
            assert!(names_within(ws, wf).is_err(), "{ws} / {wf}");
        }
    }
}
