//! Mockups' names, folders, ids and kinds. A mockup's id is its folder and name joined by `/`
//! (`auth/Sign in`); its file is `.papote/mockups/<id><extension>`, the extension telling the kind.
//! A name is one segment of a path, so it is held to what every file system takes: no `/ \ : * ? "
//! < > |`, no control character, no trailing dot or space, not `.` or `..`, and never starting with
//! `.` (hidden, and the write's staging files) or `~` (the tab's `~folder` addresses).

use std::fmt;

/// The longest name, in characters.
pub const MAX_NAME: usize = 100;
/// The most folders a mockup is nested in.
pub const MAX_DEPTH: usize = 8;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Ui,
    Wireframe,
    Html,
}

impl Kind {
    pub const ALL: [Kind; 3] = [Kind::Ui, Kind::Wireframe, Kind::Html];

    pub fn as_str(self) -> &'static str {
        match self {
            Kind::Ui => "ui",
            Kind::Wireframe => "wireframe",
            Kind::Html => "html",
        }
    }

    pub fn extension(self) -> &'static str {
        match self {
            Kind::Ui => ".ui.json",
            Kind::Wireframe => ".salt",
            Kind::Html => ".html",
        }
    }

    /// The fence language that draws it in Markdown.
    pub fn fence(self) -> &'static str {
        match self {
            Kind::Ui => "mockup-ui",
            Kind::Wireframe => "mockup-wireframe",
            Kind::Html => "mockup-html",
        }
    }

    pub fn parse(text: &str) -> Option<Kind> {
        Kind::ALL.into_iter().find(|kind| kind.as_str() == text.trim().to_ascii_lowercase())
    }

    /// The kind and the name of a file name: `Sign in.ui.json` is (`ui`, `Sign in`).
    pub fn of_file(file: &str) -> Option<(Kind, &str)> {
        // `.ui.json` first: it ends like no other.
        Kind::ALL.into_iter().find_map(|kind| file.strip_suffix(kind.extension()).filter(|stem| !stem.is_empty()).map(|stem| (kind, stem)))
    }
}

impl fmt::Display for Kind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// `text` as one name, trimmed, or why it is not one.
pub fn check_name(text: &str, what: &str) -> Result<String, String> {
    let name = text.trim();
    if name.is_empty() {
        return Err(format!("{what} is empty"));
    }
    if name.chars().count() > MAX_NAME {
        return Err(format!("{what} {name:?} is longer than {MAX_NAME} characters"));
    }
    if name == "." || name == ".." || name.starts_with('.') || name.starts_with('~') {
        return Err(format!("{what} {name:?} may not start with . or ~"));
    }
    if let Some(bad) = name.chars().find(|c| c.is_control() || matches!(c, '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|')) {
        return Err(format!("{what} {name:?} holds {bad:?}, which a file name cannot"));
    }
    if name.ends_with('.') {
        return Err(format!("{what} {name:?} may not end with a dot"));
    }
    if let Some(bad) = name.chars().find(|c| is_bidi_control(*c)) {
        return Err(format!("{what} {name:?} holds {bad:?}, a control that makes a name read differently than it is written"));
    }
    if is_device_name(name) {
        return Err(format!("{what} {name:?} is the name of a device on Windows"));
    }
    Ok(name.to_owned())
}

/// `text` as a mockup's name: [`check_name`], and not ending with a kind's extension. `Home.html`
/// written as a `ui` mockup would be the file `Home.html.ui.json`, whose id `find` would read as
/// the HTML mockup `Home`.
pub fn check_mockup_name(text: &str, what: &str) -> Result<String, String> {
    let name = check_name(text, what)?;
    let lower = name.to_lowercase();
    if let Some(kind) = Kind::ALL.into_iter().find(|kind| lower.ends_with(kind.extension())) {
        return Err(format!("{what} {name:?} ends with {}, the extension of a {} mockup's file: leave it out", kind.extension(), kind));
    }
    Ok(name)
}

/// A character that sets the direction of the text round it: it can make `evil\u{202e}lmth` read
/// as `evilhtml`. Text in a right-to-left script needs none of them.
fn is_bidi_control(c: char) -> bool {
    matches!(c, '\u{200e}' | '\u{200f}' | '\u{061c}' | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}')
}

/// `CON`, `PRN`, `AUX`, `NUL`, `COM1`..`COM9` and `LPT1`..`LPT9`, with any extension, in any case: Windows
/// opens the device, whatever follows the first dot.
fn is_device_name(name: &str) -> bool {
    let stem = name.split('.').next().unwrap_or(name).trim_end().to_ascii_uppercase();
    match stem.as_str() {
        "CON" | "PRN" | "AUX" | "NUL" => true,
        _ => ["COM", "LPT"].iter().any(|prefix| stem.strip_prefix(prefix).is_some_and(|n| matches!(n.as_bytes(), [b'1'..=b'9']))),
    }
}

/// A folder, `/`-separated (`\` read as `/`), each part a name; "" for the top level.
pub fn check_dir(text: &str) -> Result<String, String> {
    let parts: Vec<&str> = text.split(['/', '\\']).map(str::trim).filter(|part| !part.is_empty()).collect();
    if parts.len() > MAX_DEPTH {
        return Err(format!("the folder {text:?} is nested deeper than {MAX_DEPTH}"));
    }
    let mut checked = Vec::with_capacity(parts.len());
    for part in parts {
        checked.push(check_name(part, "a folder's name")?);
    }
    Ok(checked.join("/"))
}

/// The id of `name` in `dir`.
pub fn id_of(dir: &str, name: &str) -> String {
    if dir.is_empty() { name.to_owned() } else { format!("{dir}/{name}") }
}

/// An id split into its folder and its name.
pub fn split_id(id: &str) -> (&str, &str) {
    id.rsplit_once('/').unwrap_or(("", id))
}

/// `text` percent-encoded for one segment of a route: all but letters, digits and `-._~`.
pub fn encoded(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for byte in text.bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.' | b'~') {
            out.push(byte as char);
        } else {
            out.push_str(&format!("%{byte:02X}"));
        }
    }
    out
}

/// The `mockup:` link of a mockup's id, each segment percent-encoded (`mockup:auth/Sign%20in`), so
/// it stands as a Markdown link's destination whatever the name holds.
pub fn link_of(id: &str) -> String {
    let segments: Vec<String> = id.split('/').map(encoded).collect();
    format!("mockup:{}", segments.join("/"))
}

/// `text` with each `%XX` turned back into its byte; what is not UTF-8 after is left as it was.
pub fn percent_decoded(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut decoded = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        let hex = bytes.get(index + 1..index + 3).and_then(|pair| std::str::from_utf8(pair).ok()).and_then(|pair| u8::from_str_radix(pair, 16).ok());
        match (bytes[index], hex) {
            (b'%', Some(byte)) => {
                decoded.push(byte);
                index += 3;
            }
            (byte, _) => {
                decoded.push(byte);
                index += 1;
            }
        }
    }
    String::from_utf8(decoded).unwrap_or_else(|_| text.to_owned())
}
