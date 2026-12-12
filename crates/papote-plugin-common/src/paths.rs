//! Paths and places. The component sees the workspace as `/workspace`, the server sees it at its
//! real path on the host (`root`, `/`-separated), and the agent and the editor name files
//! relative to the workspace folder. Lines are 1-based for Papote and 0-based for LSP; columns
//! are 0-based UTF-16 units for both.

/// The workspace folder, as the component sees it.
pub const WORKSPACE: &str = "/workspace";

/// Whether `path` starts with a Windows drive (`C:`).
fn has_drive(path: &str) -> bool {
    let bytes = path.as_bytes();
    bytes.len() >= 2 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':'
}

/// The `file:` URI of a host path.
pub fn uri_of(host_path: &str) -> String {
    let path = host_path.replace('\\', "/");
    let path = if has_drive(&path) {
        format!("/{path}")
    } else {
        path
    };
    let mut out = String::from("file://");
    for byte in path.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'.' | b'_' | b'~' | b'/' | b':' => {
                out.push(char::from(byte))
            }
            _ => out.push_str(&format!("%{byte:02X}")),
        }
    }
    out
}

/// The host path of a local `file:` URI, `/`-separated; `None` for any other URI.
pub fn path_of_uri(uri: &str) -> Option<String> {
    let rest = uri.strip_prefix("file://")?;
    if !rest.starts_with('/') {
        return None;
    }
    let decoded = percent_decode(rest)?;
    match decoded.strip_prefix('/') {
        Some(path) if has_drive(path) => Some(path.to_owned()),
        _ => Some(decoded),
    }
}

fn percent_decode(text: &str) -> Option<String> {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' {
            let pair = bytes.get(i + 1..i + 3)?;
            // Two hex digits, nothing else: `from_str_radix` alone would take `%+1`.
            if !pair.iter().all(u8::is_ascii_hexdigit) {
                return None;
            }
            out.push(u8::from_str_radix(std::str::from_utf8(pair).ok()?, 16).ok()?);
            i += 3;
        } else {
            out.push(bytes[i]);
            i += 1;
        }
    }
    String::from_utf8(out).ok()
}

/// `host_path` relative to `root`, when it is inside. A root with a drive compares without
/// letter case, as Windows does.
pub fn relative(root: &str, host_path: &str) -> Option<String> {
    let root = root.trim_end_matches('/');
    let (head, rest) = (host_path.get(..root.len())?, &host_path[root.len()..]);
    let same = if has_drive(root) {
        head.eq_ignore_ascii_case(root)
    } else {
        head == root
    };
    if !same {
        return None;
    }
    if rest.is_empty() {
        return Some(String::new());
    }
    rest.strip_prefix('/').map(str::to_owned)
}

/// Where a URI points, for the agent and the editor: a path relative to the workspace, or, for
/// a place outside it (a standard library, a global install), its host path and `true`. A file
/// of the workspace stays relative wherever it is in it.
pub fn place(root: &str, uri: &str) -> (String, bool) {
    match path_of_uri(uri) {
        Some(path) => match relative(root, &path) {
            Some(relative) => (relative, false),
            None => (path, true),
        },
        None => (uri.to_owned(), true),
    }
}

/// Refuses a path that is not relative to the workspace, or that climbs out of it; answers it
/// `/`-separated.
pub fn checked(path: &str) -> Result<String, String> {
    let path = path.replace('\\', "/");
    let path = path.trim_start_matches("./");
    if path.is_empty() || path.starts_with('/') || has_drive(path) {
        return Err(format!(
            "{path:?} is not a path relative to the workspace folder"
        ));
    }
    if path.split('/').any(|part| part == "..") {
        return Err(format!("{path:?} climbs out of the workspace folder"));
    }
    Ok(path.to_owned())
}

/// The UTF-16 column of byte `byte` of `line`.
pub fn utf16_col(line: &str, byte: usize) -> u32 {
    let end = (0..=byte.min(line.len()))
        .rev()
        .find(|&i| line.is_char_boundary(i))
        .unwrap_or(0);
    u32::try_from(line[..end].encode_utf16().count()).unwrap_or(u32::MAX)
}

/// The UTF-16 column where `symbol` is on `line`: its first occurrence as a whole word, else
/// its first occurrence at all. `ident` says which characters make up a name, so `parse` is not
/// found whole inside `parsed`.
pub fn find_symbol(line: &str, symbol: &str, ident: impl Fn(char) -> bool) -> Option<u32> {
    if symbol.is_empty() {
        return None;
    }
    let whole = line.match_indices(symbol).find(|(at, _)| {
        let before = line[..*at].chars().next_back();
        let after = line[at + symbol.len()..].chars().next();
        !before.is_some_and(&ident) && !after.is_some_and(&ident)
    });
    let at = whole.map(|(at, _)| at).or_else(|| line.find(symbol))?;
    Some(utf16_col(line, at))
}

#[cfg(test)]
mod tests {
    use super::*;

    const ROOT: &str = "C:/work/app";

    fn ident(c: char) -> bool {
        c.is_alphanumeric() || c == '_'
    }

    #[test]
    fn uris_and_paths_round_trip_on_windows_and_unix() {
        assert_eq!(
            uri_of("C:\\work\\my app\\a.rs"),
            "file:///C:/work/my%20app/a.rs"
        );
        assert_eq!(uri_of("/home/me/a.rs"), "file:///home/me/a.rs");
        assert_eq!(
            path_of_uri("file:///c%3A/work/my%20app/a.rs").as_deref(),
            Some("c:/work/my app/a.rs")
        );
        assert_eq!(
            path_of_uri("file:///home/me/a.rs").as_deref(),
            Some("/home/me/a.rs")
        );
        assert_eq!(path_of_uri("untitled:1"), None);
        // Two hex digits or nothing: no sign, no short escape.
        assert_eq!(path_of_uri("file:///home/%+1a.rs"), None);
        assert_eq!(path_of_uri("file:///home/%-1a.rs"), None);
        assert_eq!(path_of_uri("file:///home/a%2"), None);
    }

    #[test]
    fn places_are_relative_inside_the_workspace_and_external_outside() {
        assert_eq!(
            place(ROOT, "file:///c%3A/Work/app/src/a.rs"),
            ("src/a.rs".to_owned(), false)
        );
        assert_eq!(
            place(ROOT, "file:///c%3A/work/app/node_modules/x/index.d.ts"),
            ("node_modules/x/index.d.ts".to_owned(), false)
        );
        assert_eq!(
            place(ROOT, "file:///C:/work/application/a.rs"),
            ("C:/work/application/a.rs".to_owned(), true)
        );
        assert_eq!(
            place("/home/me/app", "file:///home/me/App/a.rs"),
            ("/home/me/App/a.rs".to_owned(), true)
        );
    }

    #[test]
    fn paths_from_the_agent_stay_inside() {
        assert_eq!(checked("./src\\a.rs").as_deref(), Ok("src/a.rs"));
        assert!(checked("/etc/passwd").is_err());
        assert!(checked("C:/x.rs").is_err());
        assert!(checked("src/../../x.rs").is_err());
    }

    #[test]
    fn symbols_are_found_as_whole_words_in_utf16_columns() {
        assert_eq!(
            find_symbol("let parser = parse(x);", "parse", ident),
            Some(13)
        );
        assert_eq!(
            find_symbol("    let é = util::parse(\"1\");", "parse", ident),
            Some(18)
        );
        // The emoji is 4 bytes but 2 UTF-16 units.
        assert_eq!(find_symbol("let 😀 = a;", "a", ident), Some(9));
        assert_eq!(find_symbol("parsed", "parse", ident), Some(0));
        assert_eq!(find_symbol("x", "y", ident), None);
        assert_eq!(find_symbol("x", "", ident), None);
    }

    #[test]
    fn the_caller_says_what_a_name_is_made_of() {
        let with_dollar = |c: char| ident(c) || c == '$';
        assert_eq!(find_symbol("$parse(parse)", "parse", ident), Some(1));
        assert_eq!(find_symbol("$parse(parse)", "parse", with_dollar), Some(7));
    }
}
