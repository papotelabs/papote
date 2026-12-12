//! Host paths, which the component never opens but must compare (as the Git plugin's
//! `paths.rs`), and the redaction of credentials in git's messages.

/// `/`-separated, without a trailing `/`; a drive letter upper-cased (`c:\x\` → `C:/x`).
pub fn normalize(host: &str) -> String {
    let mut text = host.trim().replace('\\', "/");
    while text.len() > 1 && text.ends_with('/') && !text.ends_with(":/") {
        text.pop();
    }
    if is_windows_path(&text) {
        let mut chars: Vec<char> = text.chars().collect();
        chars[0] = chars[0].to_ascii_uppercase();
        text = chars.into_iter().collect();
    }
    text
}

/// A drive path (`C:/…`) or a UNC path (`//server/…`): compared without regard to case.
fn is_windows_path(text: &str) -> bool {
    let bytes = text.as_bytes();
    (bytes.len() >= 2 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':') || text.starts_with("//")
}

/// The part of `path` under `base`, both host paths, `""` when they are the same folder; None
/// when `path` is not inside `base` or leaves it with `..`.
pub fn relative_to(path: &str, base: &str) -> Option<String> {
    let (path, base) = (normalize(path), normalize(base));
    let fold = is_windows_path(&base);
    let same = |a: &str, b: &str| if fold { a.eq_ignore_ascii_case(b) } else { a == b };
    if same(&path, &base) {
        return Some(String::new());
    }
    let prefix = if base.ends_with('/') { base.clone() } else { format!("{base}/") };
    if path.len() <= prefix.len() || !path.is_char_boundary(prefix.len()) || !same(&path[..prefix.len()], &prefix) {
        return None;
    }
    let rest = &path[prefix.len()..];
    if rest.split('/').any(|segment| segment == ".." || segment == "." || segment.is_empty()) {
        return None;
    }
    Some(rest.to_owned())
}

/// The value `git rev-parse --sq-quote <one argument>` printed: ` 'C:\x\it'\''s'`.
pub fn parse_sq_quote(output: &str) -> Option<String> {
    let text = output.trim();
    let inner = text.strip_prefix('\'')?.strip_suffix('\'')?;
    Some(inner.replace("'\\''", "'").replace("'\\!'", "!"))
}

/// Text with every `user:password@` of a URL taken out: no answer ever holds a credential.
pub fn redact(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find("://") {
        let (head, tail) = rest.split_at(at + 3);
        out.push_str(head);
        let end = tail.find(|c: char| c == '/' || c.is_whitespace() || c == '\'' || c == '"').unwrap_or(tail.len());
        match tail[..end].rfind('@') {
            Some(userinfo) => rest = &tail[userinfo + 1..],
            None => rest = tail,
        }
    }
    out.push_str(rest);
    out
}
