//! Host paths, which a component never opens but must compare: the workspace folder's host path,
//! `_meta["papote/workingFolder"]` and the folders git names. A host path is written with `\` or
//! `/`, with a drive letter in either case, or as an extended-length (`\\?\C:\x`) or a UNC path:
//! [`normalize`] gives each one form, and [`relative_to`] tells whether one is inside another.

/// `/`-separated, without a trailing `/`; a drive letter upper-cased (`c:\x\` → `C:/x`); the
/// extended-length prefix taken off (`\\?\C:\x` → `C:/x`, `\\?\UNC\srv\x` → `//srv/x`).
pub fn normalize(host: &str) -> String {
    let mut text = host.trim().replace('\\', "/");
    if let Some(rest) = text.strip_prefix("//?/") {
        text = match rest.get(..4).filter(|head| head.eq_ignore_ascii_case("UNC/")) {
            Some(_) => format!("//{}", &rest[4..]),
            None => rest.to_owned(),
        };
    }
    while text.len() > 1 && text.ends_with('/') && !text.ends_with(":/") {
        text.pop();
    }
    if is_windows_path(&text) {
        text[..1].make_ascii_uppercase();
    }
    text
}

/// A drive path (`C:/…`) or a UNC path (`//server/…`): compared without regard to case.
pub fn is_windows_path(text: &str) -> bool {
    let bytes = text.as_bytes();
    (bytes.len() >= 2 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':') || text.starts_with("//")
}

/// The part of `path` under `base`, both host paths, `""` when they are the same folder; None
/// when `path` is not inside `base` or leaves it with `..`. Names are compared without regard to
/// case when `base` is a Windows path, exactly otherwise.
pub fn relative_to(path: &str, base: &str) -> Option<String> {
    let (path, base) = (normalize(path), normalize(base));
    let fold = is_windows_path(&base);
    let same = |a: &str, b: &str| if fold { a.eq_ignore_ascii_case(b) } else { a == b };
    if same(&path, &base) {
        return Some(String::new());
    }
    let prefix = if base.ends_with('/') { base.clone() } else { format!("{base}/") };
    // `get`, not an index: a multibyte character can straddle the prefix's end.
    if path.len() <= prefix.len() || !path.get(..prefix.len()).is_some_and(|head| same(head, &prefix)) {
        return None;
    }
    let rest = &path[prefix.len()..];
    if rest.split('/').any(|segment| segment == ".." || segment == "." || segment.is_empty()) {
        return None;
    }
    Some(rest.to_owned())
}

#[cfg(test)]
mod tests;
