//! Model names as the person types them or ollama.com lists them, checked before any URL or
//! program argument is built from them: `qwen3`, `qwen3:8b`, `user/model:tag`. A name is one or
//! two parts of letters, digits, `.`, `_` and `-` (starting with a letter or a digit, no `..`),
//! then an optional tag of the same characters; no host, no other separator, no space. The
//! search words are percent-encoded whole.

use crate::api::BASE_URL;

/// Where the catalogue is searched.
pub const SEARCH_URL: &str = "https://ollama.com/search";
/// Where a model's page is.
pub const SITE: &str = "https://ollama.com";
/// Where a tag's manifest is read.
pub const REGISTRY: &str = "https://registry.ollama.ai/v2";
/// The longest part of a name, and the longest tag.
const MAX_PART: usize = 80;
/// The longest search, in characters.
pub const MAX_QUERY: usize = 100;

/// A model named on the registry: its namespace (`None` for the library's own models), its
/// name and its tag (`latest` when none was given).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ModelRef {
    pub namespace: Option<String>,
    pub name: String,
    pub tag: String,
}

/// Whether `part` is a part of a name: 1 to 80 of `[A-Za-z0-9._-]`, first a letter or digit.
pub fn is_part(part: &str) -> bool {
    part.len() <= MAX_PART
        && part
            .chars()
            .next()
            .is_some_and(|c| c.is_ascii_alphanumeric())
        && part
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-'))
        && !part.contains("..")
}

/// Whether `tag` is a tag: 1 to 80 of `[A-Za-z0-9._-]`, first a letter, a digit or `_`.
pub fn is_tag(tag: &str) -> bool {
    tag.len() <= MAX_PART
        && tag
            .chars()
            .next()
            .is_some_and(|c| c.is_ascii_alphanumeric() || c == '_')
        && tag
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-'))
        && !tag.contains("..")
}

const BAD_NAME: &str = "Give a model's name as ollama.com writes it: qwen3, qwen3:8b or user/model:tag, with letters, digits, dots, dashes and underscores only.";

impl ModelRef {
    /// `text` read as a name, trimmed; `library/` before it is the library's own.
    pub fn parse(text: &str) -> Result<ModelRef, String> {
        let text = text.trim();
        let (path, tag) = match text.split_once(':') {
            Some((path, tag)) => (path, Some(tag)),
            None => (text, None),
        };
        let tag = tag.unwrap_or("latest");
        if !is_tag(tag) {
            return Err(BAD_NAME.into());
        }
        let parts: Vec<&str> = path.split('/').collect();
        let (namespace, name) = match parts.as_slice() {
            [name] => (None, *name),
            ["library", name] => (None, *name),
            [namespace, name] => (Some(*namespace), *name),
            _ => return Err(BAD_NAME.into()),
        };
        if !is_part(name) || !namespace.is_none_or(is_part) {
            return Err(BAD_NAME.into());
        }
        Ok(ModelRef {
            namespace: namespace.map(str::to_owned),
            name: name.to_owned(),
            tag: tag.to_owned(),
        })
    }

    /// The name without its tag, as Ollama and ollama.com write it: `qwen3`, `user/model`.
    pub fn path(&self) -> String {
        match &self.namespace {
            Some(ns) => format!("{ns}/{}", self.name),
            None => self.name.clone(),
        }
    }

    /// The whole name, as `ollama pull` takes it: `qwen3:8b`, `user/model:tag`.
    pub fn full(&self) -> String {
        format!("{}:{}", self.path(), self.tag)
    }

    /// The tag's manifest on the registry; the library's models are under `library/`.
    pub fn manifest_url(&self) -> String {
        let ns = self.namespace.as_deref().unwrap_or("library");
        format!("{REGISTRY}/{ns}/{}/manifests/{}", self.name, self.tag)
    }

    /// The model's page on ollama.com.
    pub fn page_url(&self) -> String {
        match &self.namespace {
            Some(ns) => format!("{SITE}/{ns}/{}", self.name),
            None => format!("{SITE}/library/{}", self.name),
        }
    }
}

/// The search page for `query`, its words percent-encoded; refused when empty or too long.
pub fn search_url(query: &str) -> Result<String, String> {
    let query = query.trim();
    if query.is_empty() {
        return Err("Type what to search for.".into());
    }
    if query.chars().count() > MAX_QUERY {
        return Err(format!("A search holds at most {MAX_QUERY} characters."));
    }
    let mut encoded = String::with_capacity(query.len() * 3);
    for byte in query.bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'.' | b'_' | b'~') {
            encoded.push(char::from(byte));
        } else {
            encoded.push_str(&format!("%{byte:02X}"));
        }
    }
    Ok(format!("{SEARCH_URL}?q={encoded}"))
}

/// Whether `name`, a model Ollama lists, may be passed to `ollama` as an argument: never an
/// option (a leading `-`), no space or control character, not too long.
pub fn is_local_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 300
        && !name.starts_with('-')
        && name.chars().all(|c| c.is_ascii_graphic() && c != '"')
}

/// Where Ollama answers `path` (`/api/generate`).
pub fn api(path: &str) -> String {
    format!("{BASE_URL}{path}")
}
