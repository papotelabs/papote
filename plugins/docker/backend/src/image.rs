//! The Connections helper's image (the `helperImage` setting), checked before it reaches
//! `docker run`: the scan runs it as root with the host's process list visible, so only a plain
//! image reference passes, never a value docker would take as a flag (`-…`) or anything else.
//!
//! Conservative on purpose: `[registry[:port]/]name[/name…][:tag][@sha256:<64 hex>]`, each name
//! lowercase letters and digits joined by single `.`, `_` or `-`; the registry a host name of
//! lowercase letters, digits, `.` and `-` with an optional port. The manifest's `pattern` says the
//! same, so the settings form refuses what this refuses.

/// The image a scan runs when the setting is empty.
pub const DEFAULT: &str = "busybox:1.37";

/// The longest reference taken, in bytes.
const MAX_LEN: usize = 255;

/// Whether `reference` is an image reference the scan may run.
pub fn is_reference(reference: &str) -> bool {
    if reference.is_empty() || reference.len() > MAX_LEN {
        return false;
    }
    let (rest, digest) = match reference.split_once('@') {
        Some((rest, digest)) => (rest, Some(digest)),
        None => (reference, None),
    };
    if digest.is_some_and(|digest| !is_digest(digest)) {
        return false;
    }
    let mut parts: Vec<&str> = rest.split('/').collect();
    let first = parts[0];
    // A first part followed by more is a registry when it has a port, a dot, or is localhost.
    if parts.len() > 1 && (first.contains(':') || first.contains('.') || first == "localhost") {
        if !is_registry(first) {
            return false;
        }
        parts.remove(0);
    }
    let Some(last) = parts.pop() else { return false };
    let (name, tag) = match last.split_once(':') {
        Some((name, tag)) => (name, Some(tag)),
        None => (last, None),
    };
    if tag.is_some_and(|tag| !is_tag(tag)) {
        return false;
    }
    parts.iter().all(|part| is_name(part)) && is_name(name)
}

/// `sha256:` and 64 lowercase hex digits.
fn is_digest(digest: &str) -> bool {
    digest.strip_prefix("sha256:").is_some_and(|hex| hex.len() == 64 && hex.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b)))
}

/// `[a-z0-9]+([._-][a-z0-9]+)*`.
fn is_name(part: &str) -> bool {
    joined(part, b"._-")
}

/// A host name of lowercase labels joined by `.` or `-`, then an optional `:port`.
fn is_registry(part: &str) -> bool {
    let (host, port) = match part.split_once(':') {
        Some((host, port)) => (host, Some(port)),
        None => (part, None),
    };
    let port_ok = port.is_none_or(|port| port.bytes().all(|b| b.is_ascii_digit()) && port.parse::<u16>().is_ok_and(|n| n > 0));
    port_ok && joined(host, b".-")
}

/// `[A-Za-z0-9_][A-Za-z0-9_.-]{0,127}`.
fn is_tag(tag: &str) -> bool {
    let word = |b: u8| b.is_ascii_alphanumeric() || b == b'_';
    tag.len() <= 128 && tag.bytes().next().is_some_and(word) && tag.bytes().all(|b| word(b) || b == b'.' || b == b'-')
}

/// Lowercase letters and digits, with single `separators` between them, never at either end.
fn joined(part: &str, separators: &[u8]) -> bool {
    let alnum = |b: u8| b.is_ascii_lowercase() || b.is_ascii_digit();
    let bytes = part.as_bytes();
    !bytes.is_empty()
        && alnum(bytes[0])
        && alnum(bytes[bytes.len() - 1])
        && bytes.windows(2).all(|w| alnum(w[0]) || alnum(w[1]))
        && bytes.iter().all(|&b| alnum(b) || separators.contains(&b))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plain_references_pass() {
        for reference in [
            DEFAULT,
            "busybox",
            "library/busybox:latest",
            "docker.io/library/busybox:1.37",
            "ghcr.io/team/tools/helper:v1.2_3",
            "localhost:5000/helper",
            "registry.example.com:443/a-b/c_d:1",
            "localhost/helper",
            "busybox@sha256:0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef",
            "busybox:1.37@sha256:0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef",
        ] {
            assert!(is_reference(reference), "{reference}");
        }
    }

    #[test]
    fn flags_and_anything_else_are_refused() {
        for reference in [
            "",
            "-v",
            "--privileged",
            "--volume=/:/host",
            "busybox --privileged",
            "Busybox",
            "busy box",
            "busybox:",
            "busybox:-x",
            ":tag",
            "/busybox",
            "busybox/",
            "a//b",
            "a..b",
            "-a/b",
            "host:99999/x",
            "host:port/x",
            "busybox@sha256:short",
            "busybox@md5:0123456789abcdef0123456789abcdef",
            "busybox\nrm",
            "busybox;sh",
            "$(id)",
            &"a".repeat(MAX_LEN + 1),
        ] {
            assert!(!is_reference(reference), "{reference:?}");
        }
    }
}
