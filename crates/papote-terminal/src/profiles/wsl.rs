//! One profile per WSL distribution, from `wsl.exe -l -q`.
//!
//! *Verified* 2026-12-04 on Windows 11 23H2: `wsl.exe -l -q` prints UTF-16LE with no byte
//! order mark and `\r\n` line ends (`d\0o\0c\0k\0e\0r\0-\0…\r\0\n\0`). With `WSL_UTF8=1` in
//! the environment it prints UTF-8 instead, so both are decoded.

use super::{Candidate, PROBE_TIMEOUT, System, path_str};
use std::path::Path;

/// The distributions of `wsl.exe` as profiles `wsl:<name>`, started with `wsl.exe -d <name>`.
/// None when `wsl.exe` is missing, fails (WSL not installed, no distribution) or times out.
pub(crate) async fn distributions(sys: &dyn System, wsl_exe: &Path) -> Vec<Candidate> {
    if !sys.is_executable_file(wsl_exe).await {
        return Vec::new();
    }
    let Some(exe) = path_str(wsl_exe) else {
        return Vec::new();
    };
    let Some(out) = sys.probe(wsl_exe, &["-l", "-q"], PROBE_TIMEOUT).await else {
        return Vec::new();
    };
    parse_list(&out)
        .into_iter()
        .map(|name| {
            let argv = vec![exe.clone(), "-d".to_owned(), name.clone()];
            // The identity only needs to differ per distribution; it is never opened.
            let identity = wsl_exe.join(&name);
            Candidate::new(format!("wsl:{name}"), name, "server", argv, identity)
        })
        .collect()
}

/// The distribution names of `wsl -l -q`'s output: decoded, trimmed, without blank lines and
/// without Docker Desktop's own (`docker-desktop`, `docker-desktop-data`), which are not
/// shells a person uses.
pub(crate) fn parse_list(out: &[u8]) -> Vec<String> {
    decode(out)
        .lines()
        .map(|line| line.trim_matches(|c: char| c.is_whitespace() || c == '\u{feff}' || c == '\0'))
        .filter(|name| !name.is_empty() && !name.starts_with("docker-desktop"))
        .map(str::to_owned)
        .collect()
}

/// UTF-16LE when the output has a byte order mark or a NUL in an odd position (every ASCII
/// character of UTF-16LE has one), else UTF-8; invalid sequences become U+FFFD.
fn decode(out: &[u8]) -> String {
    let utf16 = out.starts_with(&[0xff, 0xfe])
        || (out.len() >= 2 && out.chunks_exact(2).any(|pair| pair[1] == 0));
    if !utf16 {
        return String::from_utf8_lossy(out).into_owned();
    }
    let units: Vec<u16> = out
        .chunks_exact(2)
        .map(|pair| u16::from_le_bytes([pair[0], pair[1]]))
        .collect();
    String::from_utf16_lossy(&units)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn utf16le(s: &str) -> Vec<u8> {
        s.encode_utf16().flat_map(u16::to_le_bytes).collect()
    }

    #[test]
    fn decodes_utf16_as_this_machine_prints_it() {
        let out = utf16le("Ubuntu\r\ndocker-desktop\r\n\r\nDebian\r\n");
        assert_eq!(parse_list(&out), ["Ubuntu", "Debian"]);
    }

    #[test]
    fn decodes_utf16_with_a_byte_order_mark() {
        let mut out = vec![0xff, 0xfe];
        out.extend(utf16le("Ubuntu-22.04\r\n"));
        assert_eq!(parse_list(&out), ["Ubuntu-22.04"]);
    }

    #[test]
    fn decodes_utf8_under_wsl_utf8() {
        let out = b"Ubuntu\r\ndocker-desktop-data\r\nkali-linux\n";
        assert_eq!(parse_list(out), ["Ubuntu", "kali-linux"]);
    }

    #[test]
    fn empty_output_lists_nothing() {
        assert!(parse_list(&[]).is_empty());
        assert!(parse_list(&utf16le("\r\n")).is_empty());
    }
}
