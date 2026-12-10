//! The route a `shell.link` owner answers: it must stay under one of the owner's own tabs.

use crate::ids::WorkspaceSlug;

/// A route stays under one of the owner's tabs: `/w/<ws>/<tab>`, then the end, `/`, `?` or
/// `#`; no control character, no `\`, no `.` or `..` segment.
pub(crate) fn check_route(
    route: &str,
    workspace: &WorkspaceSlug,
    tabs: &[String],
) -> Result<(), String> {
    if route.chars().any(|c| c.is_control() || c == '\\') {
        return Err(format!("route {route:?} holds a control character or '\\'"));
    }
    let prefix = format!("/w/{workspace}/");
    let rest = route
        .strip_prefix(&prefix)
        .ok_or_else(|| format!("route {route:?} is not under {prefix}"))?;
    let end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
    let tab = &rest[..end];
    if !tabs.iter().any(|t| t == tab) {
        return Err(format!("route {route:?} leaves the plugin's own tabs"));
    }
    let path = rest[end..].split(['?', '#']).next().unwrap_or_default();
    for segment in path.split('/') {
        // The browser reads `%2e%2e` as `..`, and `%2f` or `%5c` as a separator.
        let decoded = percent_decode(segment);
        if decoded == "." || decoded == ".." {
            return Err(format!("route {route:?} has a '.' or '..' segment"));
        }
        if decoded
            .chars()
            .any(|c| c == '/' || c == '\\' || c.is_control())
        {
            return Err(format!(
                "route {route:?} has an encoded separator or control character"
            ));
        }
    }
    Ok(())
}

/// `%XX` escapes read as bytes (a malformed escape stays as written; bytes that are not UTF-8
/// become U+FFFD, which no check here cares about). Shared with the `show:` link check
/// ([`crate::show_link`]).
pub(crate) fn percent_decode(segment: &str) -> String {
    let bytes = segment.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        let escaped = match bytes.get(i..i + 3) {
            Some([b'%', hi, lo]) => (char::from(*hi).to_digit(16))
                .zip(char::from(*lo).to_digit(16))
                .and_then(|(hi, lo)| u8::try_from(hi * 16 + lo).ok()),
            _ => None,
        };
        match escaped {
            Some(byte) => {
                out.push(byte);
                i += 3;
            }
            None => {
                out.push(bytes[i]);
                i += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}
