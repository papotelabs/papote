//! The store page keys of `plugin.json` (wiki: Plugin manifest, Store page): `publisher`,
//! `about`, `screenshots`, `keywords`, `homepage`, `repository`, `support`, `license`,
//! `releaseNotes`.
//!
//! **Lenient, unlike the core keys:** a store key that breaks a rule (wrong type, over a limit,
//! a non-https URL, an escaping path, a control character) is **dropped with a warning** and the
//! manifest still loads; the warnings reach the shell ([`super::view::PluginView::warnings`]).
//! Within a list (`screenshots`, `keywords`) a bad item drops that item only; a list over its
//! count drops the whole key. An unknown key is still refused by the strict reader.
//!
//! Checks that need the disk (an image exists, is a real image, inside the plugin folder) are
//! the host's; it drops what fails them with a warning too.
//!
//! **Not claimable:** origin badge, source, signature, rating and install counts belong to the
//! catalogue; there is no key for them, so a manifest that writes one is refused as unknown.

use super::names::check_relative_path;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use ts_rs::TS;

/// Longest `about`, in characters (the wiki's limit).
pub const MAX_ABOUT: usize = 20_000;
/// Longest `releaseNotes`, in characters (the wiki's limit).
pub const MAX_RELEASE_NOTES: usize = 5_000;
/// Most screenshots (the wiki's limit).
pub const MAX_SCREENSHOTS: usize = 8;
/// Most keywords (the wiki's limit).
pub const MAX_KEYWORDS: usize = 10;
/// Longest `publisher.name`, in characters (chosen: a company or person's name).
pub const MAX_PUBLISHER_NAME: usize = 64;
/// Longest keyword, in characters (chosen: "short strings").
pub const MAX_KEYWORD: usize = 32;
/// Longest screenshot caption, in characters (chosen: one sentence).
pub const MAX_CAPTION: usize = 200;
/// Longest URL, in bytes.
pub const MAX_URL: usize = 2_048;
/// Longest `license` expression, in bytes.
pub const MAX_LICENSE: usize = 128;
/// Longest image path, in bytes.
pub const MAX_IMAGE_PATH: usize = 256;

/// `publisher`: display only. The origin badge comes from the signing key, never from this.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct Publisher {
    /// One line, at most [`MAX_PUBLISHER_NAME`] characters.
    pub name: String,
    /// An https URL; dropped alone (with a warning) when invalid, the name stays.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub url: Option<String>,
}

/// One `screenshots` item. `path` is relative to the plugin folder, checked on disk by the host;
/// `plugin.asset` serves it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[ts(export)]
pub struct Screenshot {
    /// A `.png`, `.webp`, `.jpg` or `.jpeg` file in the plugin folder, as written.
    pub path: String,
    /// One line, at most [`MAX_CAPTION`] characters; may be empty.
    pub caption: String,
}

/// The kinds of image a plugin may show, each with its fixed content type: the type comes from
/// the extension, never from the file, and the host checks the file's first bytes agree.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ImageKind {
    /// `.png`.
    Png,
    /// `.jpg`, `.jpeg`.
    Jpeg,
    /// `.webp`.
    Webp,
    /// `.svg`: shown only as an image (`<img>`), never inlined, so its scripts never run.
    Svg,
}

impl ImageKind {
    /// The kind of `path` by its extension (any case); `None` for any other file.
    pub fn of(path: &str) -> Option<Self> {
        let ext = path.rsplit_once('.')?.1.to_ascii_lowercase();
        match ext.as_str() {
            "png" => Some(Self::Png),
            "jpg" | "jpeg" => Some(Self::Jpeg),
            "webp" => Some(Self::Webp),
            "svg" => Some(Self::Svg),
            _ => None,
        }
    }

    /// Its content type.
    pub fn mime(self) -> &'static str {
        match self {
            Self::Png => "image/png",
            Self::Jpeg => "image/jpeg",
            Self::Webp => "image/webp",
            Self::Svg => "image/svg+xml",
        }
    }

    /// Whether `head` (the file's first bytes, 16 or more) starts like this kind of image.
    pub fn matches(self, head: &[u8]) -> bool {
        match self {
            Self::Png => head.starts_with(b"\x89PNG\r\n\x1a\n"),
            Self::Jpeg => head.starts_with(&[0xFF, 0xD8, 0xFF]),
            Self::Webp => head.len() >= 12 && &head[..4] == b"RIFF" && &head[8..12] == b"WEBP",
            Self::Svg => {
                let head = head.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(head);
                head.iter()
                    .find(|b| !b.is_ascii_whitespace())
                    .is_some_and(|b| *b == b'<')
            }
        }
    }
}

/// The store keys as written: any JSON, so a wrong type is a warning, not a refusal.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct RawStorePage {
    pub(crate) publisher: Option<Value>,
    pub(crate) about: Option<Value>,
    pub(crate) screenshots: Option<Value>,
    pub(crate) keywords: Option<Value>,
    pub(crate) homepage: Option<Value>,
    pub(crate) repository: Option<Value>,
    pub(crate) support: Option<Value>,
    pub(crate) license: Option<Value>,
    pub(crate) release_notes: Option<Value>,
}

/// The store keys that passed. An absent or dropped key is `None` or empty: its part of the
/// page is left out (`description` stands in for `about`).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct StorePage {
    /// `publisher`.
    pub publisher: Option<Publisher>,
    /// `about`, Markdown.
    pub about: Option<String>,
    /// The relative image paths `about` shows (`![alt](path)`), in order, each once.
    pub about_images: Vec<String>,
    /// `screenshots`.
    pub screenshots: Vec<Screenshot>,
    /// `keywords`.
    pub keywords: Vec<String>,
    /// `homepage`, https.
    pub homepage: Option<String>,
    /// `repository`, https.
    pub repository: Option<String>,
    /// `support`, https.
    pub support: Option<String>,
    /// `license`, an SPDX expression.
    pub license: Option<String>,
    /// `releaseNotes`, Markdown.
    pub release_notes: Option<String>,
}

/// Bidi overrides and isolates: they can make text read other than it is ("Trojan source").
fn is_bidi_control(c: char) -> bool {
    matches!(c, '\u{202A}'..='\u{202E}' | '\u{2066}'..='\u{2069}')
}

/// One line of display text: not blank, at most `max` characters, no control character.
pub fn check_line(text: &str, max: usize) -> Result<(), String> {
    if text.trim().is_empty() {
        return Err("is empty".into());
    }
    check_text(text, max, false)
}

/// Markdown or a line: at most `max` characters, no control character but (in Markdown)
/// tab and line breaks, no bidi override.
fn check_text(text: &str, max: usize, multiline: bool) -> Result<(), String> {
    if text.chars().count() > max {
        return Err(format!("is over {max} characters"));
    }
    let allowed = |c: char| multiline && matches!(c, '\n' | '\r' | '\t');
    if let Some(c) = text
        .chars()
        .find(|&c| (c.is_control() && !allowed(c)) || is_bidi_control(c))
    {
        return Err(format!("holds the control character U+{:04X}", c as u32));
    }
    Ok(())
}

/// An `https://host[:port][/…]` URL: lowercase scheme, an ASCII host of letters, digits, `-`
/// and `.` (no user info, which can disguise the host, no IP literal in brackets), printable
/// ASCII only, at most [`MAX_URL`] bytes.
pub fn check_https_url(url: &str) -> Result<(), String> {
    if url.len() > MAX_URL {
        return Err(format!("is over {MAX_URL} bytes"));
    }
    let rest = url
        .strip_prefix("https://")
        .ok_or_else(|| format!("{url:?} is not an https:// URL"))?;
    if !url.chars().all(|c| c.is_ascii_graphic()) || url.contains('\\') {
        return Err(format!(
            "{url:?} may hold only printable ASCII, without spaces or '\\'"
        ));
    }
    let authority = rest.split(['/', '?', '#']).next().unwrap_or("");
    let (host, port) = match authority.split_once(':') {
        Some((h, p)) => (h, Some(p)),
        None => (authority, None),
    };
    let host_ok = !host.is_empty()
        && host.len() <= 253
        && host
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '.'))
        && !host.starts_with(['.', '-'])
        && !host.ends_with(['.', '-'])
        && !host.contains("..");
    let port_ok = port.is_none_or(|p| {
        p.chars().all(|c| c.is_ascii_digit()) && p.parse::<u16>().is_ok_and(|n| n > 0)
    });
    if host_ok && port_ok {
        Ok(())
    } else {
        Err(format!("{url:?} has no valid host"))
    }
}

/// An SPDX license expression: ids (`MIT`, `LicenseRef-x`, `GPL-2.0+`) joined by `AND`, `OR`,
/// `WITH`, with balanced parentheses. The id is not checked against SPDX's list.
pub fn check_license(text: &str) -> Result<(), String> {
    if text.trim().is_empty() || text.len() > MAX_LICENSE {
        return Err(format!("must be 1 to {MAX_LICENSE} bytes"));
    }
    let spaced = text.replace('(', " ( ").replace(')', " ) ");
    let mut depth = 0i32;
    let mut expect_id = true;
    for token in spaced.split_whitespace() {
        match token {
            "(" if expect_id => depth += 1,
            ")" if !expect_id && depth > 0 => depth -= 1,
            "AND" | "OR" | "WITH" if !expect_id => expect_id = true,
            id if expect_id
                && !matches!(id, "AND" | "OR" | "WITH")
                && id
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '+')) =>
            {
                expect_id = false;
            }
            _ => return Err(format!("{text:?} is not an SPDX license expression")),
        }
    }
    if depth != 0 || expect_id {
        return Err(format!("{text:?} is not an SPDX license expression"));
    }
    Ok(())
}

/// A relative image path inside the plugin folder (no `..`, no absolute or drive path, no
/// `\`), of one of `kinds`.
pub fn check_image_path(path: &str, kinds: &[ImageKind]) -> Result<(), String> {
    if path.len() > MAX_IMAGE_PATH {
        return Err(format!("path is over {MAX_IMAGE_PATH} bytes"));
    }
    check_text(path, MAX_IMAGE_PATH, false)?;
    check_relative_path(path)?;
    match ImageKind::of(path) {
        Some(k) if kinds.contains(&k) => Ok(()),
        _ => Err(format!("{path:?} is not an image of an allowed kind")),
    }
}

/// Kinds a screenshot or an image in `about` may be.
pub const PICTURE_KINDS: [ImageKind; 3] = [ImageKind::Png, ImageKind::Webp, ImageKind::Jpeg];
/// Kinds a `logo` may be (wiki: SVG or PNG).
pub const LOGO_KINDS: [ImageKind; 2] = [ImageKind::Svg, ImageKind::Png];

/// The targets of the inline images of a Markdown text, `![alt](target "title")` or
/// `![alt](<target>)`. Reference-style images are not resolved: the shell shows only the
/// images [`StorePage::about_images`] lists.
pub fn markdown_images(text: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut rest = text;
    while let Some(start) = rest.find("![") {
        rest = &rest[start + 2..];
        let Some(close) = rest.find(']') else { break };
        let after = &rest[close + 1..];
        let Some(inner) = after.strip_prefix('(') else {
            continue;
        };
        let target = match inner.strip_prefix('<') {
            Some(angled) => angled.split('>').next().unwrap_or(""),
            None => inner.split([')', ' ', '\t', '\n']).next().unwrap_or(""),
        };
        if !out.iter().any(|t| t == target) {
            out.push(target.to_owned());
        }
        rest = inner;
    }
    out
}

/// Keeps a value when `check` passes on it, else records why under `field`.
struct Reader {
    warnings: Vec<String>,
}

impl Reader {
    fn warn(&mut self, field: &str, why: impl std::fmt::Display) {
        self.warnings.push(format!("{field}: {why}; dropped"));
    }

    fn string(&mut self, field: &str, value: Option<Value>) -> Option<String> {
        match value? {
            Value::Null => None,
            Value::String(s) => Some(s),
            _ => {
                self.warn(field, "must be a string");
                None
            }
        }
    }

    fn checked(
        &mut self,
        field: &str,
        value: Option<Value>,
        check: impl Fn(&str) -> Result<(), String>,
    ) -> Option<String> {
        let text = self.string(field, value)?;
        match check(&text) {
            Ok(()) => Some(text),
            Err(e) => {
                self.warn(field, e);
                None
            }
        }
    }

    fn list(&mut self, field: &str, value: Option<Value>, max: usize) -> Vec<Value> {
        match value {
            None | Some(Value::Null) => Vec::new(),
            Some(Value::Array(items)) if items.len() <= max => items,
            Some(Value::Array(_)) => {
                self.warn(field, format!("holds more than {max} items"));
                Vec::new()
            }
            Some(_) => {
                self.warn(field, "must be a list");
                Vec::new()
            }
        }
    }

    fn publisher(&mut self, value: Option<Value>) -> Option<Publisher> {
        let mut map = match value? {
            Value::Null => return None,
            Value::Object(map) => map,
            _ => {
                self.warn("publisher", "must be an object { name, url? }");
                return None;
            }
        };
        if let Some(key) = map.keys().find(|k| !matches!(k.as_str(), "name" | "url")) {
            self.warn("publisher", format!("unknown key {key:?}"));
            return None;
        }
        let name = self.checked("publisher.name", map.remove("name"), |s| {
            check_line(s, MAX_PUBLISHER_NAME)
        });
        let Some(name) = name else {
            if !self
                .warnings
                .iter()
                .any(|w| w.starts_with("publisher.name"))
            {
                self.warn("publisher", "has no name");
            }
            return None;
        };
        let url = self.checked("publisher.url", map.remove("url"), check_https_url);
        Some(Publisher { name, url })
    }

    fn screenshots(&mut self, value: Option<Value>) -> Vec<Screenshot> {
        let mut out = Vec::new();
        for (i, item) in self
            .list("screenshots", value, MAX_SCREENSHOTS)
            .into_iter()
            .enumerate()
        {
            let field = format!("screenshots[{i}]");
            let shot: Result<Screenshot, _> = serde_json::from_value(item);
            let checked = shot.map_err(|e| e.to_string()).and_then(|s| {
                check_image_path(&s.path, &PICTURE_KINDS)?;
                if !s.caption.is_empty() {
                    check_line(&s.caption, MAX_CAPTION).map_err(|e| format!("caption {e}"))?;
                }
                Ok(s)
            });
            match checked {
                Ok(s) if out.iter().any(|o: &Screenshot| o.path == s.path) => {
                    self.warn(&field, "repeats a path");
                }
                Ok(s) => out.push(s),
                Err(e) => self.warn(&field, e),
            }
        }
        out
    }

    fn keywords(&mut self, value: Option<Value>) -> Vec<String> {
        let mut out: Vec<String> = Vec::new();
        for (i, item) in self
            .list("keywords", value, MAX_KEYWORDS)
            .into_iter()
            .enumerate()
        {
            let field = format!("keywords[{i}]");
            if let Some(k) = self.checked(&field, Some(item), |s| check_line(s, MAX_KEYWORD))
                && !out.iter().any(|o| o.eq_ignore_ascii_case(&k))
            {
                out.push(k);
            }
        }
        out
    }

    fn about(&mut self, value: Option<Value>) -> (Option<String>, Vec<String>) {
        let Some(about) = self.checked("about", value, |s| check_text(s, MAX_ABOUT, true)) else {
            return (None, Vec::new());
        };
        let images = markdown_images(&about);
        for image in &images {
            if let Err(e) = check_image_path(image, &PICTURE_KINDS) {
                self.warn("about", format!("image {e}"));
                return (None, Vec::new());
            }
        }
        (Some(about), images)
    }
}

/// Checks the store keys; returns what passed and a warning per dropped key or item.
pub fn read(raw: RawStorePage) -> (StorePage, Vec<String>) {
    let mut r = Reader {
        warnings: Vec::new(),
    };
    let (about, about_images) = r.about(raw.about);
    let page = StorePage {
        publisher: r.publisher(raw.publisher),
        about,
        about_images,
        screenshots: r.screenshots(raw.screenshots),
        keywords: r.keywords(raw.keywords),
        homepage: r.checked("homepage", raw.homepage, check_https_url),
        repository: r.checked("repository", raw.repository, check_https_url),
        support: r.checked("support", raw.support, check_https_url),
        license: r.checked("license", raw.license, check_license),
        release_notes: r.checked("releaseNotes", raw.release_notes, |s| {
            check_text(s, MAX_RELEASE_NOTES, true)
        }),
    };
    (page, r.warnings)
}
