//! Host paths, which the component never opens but must compare (`papote-plugin-support`'s
//! `paths`, as the Git plugin does), and the redaction of credentials in git's messages.

/// The host paths' comparison, shared with the Git and Files plugins.
pub use papote_plugin_support::paths::{normalize, relative_to};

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
