//! Host paths, which the component never opens but must compare: the workspace folder's host
//! path (learnt from git, since the runner keeps it out of the component, wiki: Plugin sandbox ›
//! Names inside the component), `_meta["papote/workingFolder"]` and the folders git names. And
//! the checks on what the agent passes: a path relative to the repository's top, a revision.

/// The bytes looked at for a NUL, as git does to call a file binary.
const BINARY_PROBE: usize = 8000;

/// Whether `bytes` are binary as git decides: a NUL in the first 8000 bytes.
pub fn is_binary(bytes: &[u8]) -> bool {
    bytes[..bytes.len().min(BINARY_PROBE)].contains(&0)
}

/// `/`-separated, without a trailing `/`; a drive letter upper-cased (`c:\x\` → `C:/x`).
pub fn normalize(host: &str) -> String {
    let mut text = host.trim().replace('\\', "/");
    // The extended-length prefix: `\\?\C:\x` is `C:/x`, `\\?\UNC\srv\x` is `//srv/x`.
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

/// The value `git rev-parse --sq-quote <one argument>` printed: ` 'C:\x\it'\''s'`.
pub fn parse_sq_quote(output: &str) -> Option<String> {
    let text = output.trim();
    let inner = text.strip_prefix('\'')?.strip_suffix('\'')?;
    Some(inner.replace("'\\''", "'").replace("'\\!'", "!"))
}

/// The most characters of an agent's text an error message repeats.
const CLIP: usize = 200;

/// `text` cut to [`CLIP`] characters, for a message: a hostile argument could be megabytes.
pub fn clip(text: &str) -> String {
    match text.char_indices().nth(CLIP) {
        Some((end, _)) => format!("{}…", &text[..end]),
        None => text.to_owned(),
    }
}

/// A path the agent gave, relative to the repository's top: `/`-separated (a `\` is taken as
/// one), not absolute, no `..`, no NUL. Answers it as git takes it.
pub fn repo_path(path: &str) -> Result<String, String> {
    let text = path.trim().replace('\\', "/");
    let text = text.trim_start_matches("./").trim_end_matches('/').to_owned();
    if text.is_empty() {
        return Err("path is empty: give a file's path relative to the repository's top".to_owned());
    }
    if text.starts_with('/') || is_windows_path(&text) {
        return Err(format!("{} is absolute: give the path relative to the repository's top", clip(path)));
    }
    if text.contains('\0') || text.split('/').any(|segment| segment == "..") {
        return Err(format!("{} leaves the repository's top: give a path inside it", clip(path)));
    }
    Ok(text)
}

/// A revision the agent gave (`HEAD~2`, `main`, a hash): never an option, no whitespace or
/// control character, at most 256 bytes.
pub fn revision(rev: &str) -> Result<String, String> {
    let text = rev.trim();
    if text.is_empty() {
        return Err("the revision is empty: give a branch, a tag or a commit hash".to_owned());
    }
    if text.starts_with('-') {
        return Err(format!("{} is not a revision: it may not start with -", clip(text)));
    }
    if text.len() > 256 || text.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return Err(format!("{} is not a revision: no spaces or control characters", clip(text)));
    }
    Ok(text.to_owned())
}

/// Text from git with every `user:password@` of a URL taken out (wiki: Git plugin › Rules for
/// the tools: no answer ever contains a credential).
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
