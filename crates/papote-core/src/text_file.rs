//! Text of the files the person may edit by hand (`general.json`, `experimental.json`, agent
//! files), read the same way whichever editor saved them.

/// `text` without the byte order mark a Windows editor (Notepad) may put at its start: JSON and
/// a Markdown header must not fail to read for it.
pub(crate) fn without_bom(text: &str) -> &str {
    text.strip_prefix('\u{feff}').unwrap_or(text)
}
