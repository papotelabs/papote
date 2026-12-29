//! `papote.show_file`: the agent shows the person files of the conversation's working folder
//! (a screenshot it took, an image, a file it made) as a `file` card. The files are kept as
//! attachments of the conversation, tied to the tool's result message, so they stay and go
//! with it; the model gets a text naming them, never their bytes.
//!
//! The person's window fetches each file by the id on the card: an image with
//! `attachment.get`, any other file with `attachment.getFile` (in parts).
//!
//! The core does no disk access itself: the paths are checked here ([`clean_path`]), then read
//! through [`FolderFiles`], which refuses what leaves the folder once links are resolved.

use crate::attachment::ImageLimits;
use crate::attachment::file::human_size;
use crate::ids::AttachmentId;
use async_trait::async_trait;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::path::Path;
use ts_rs::TS;

/// Dotted name of the tool.
pub const SHOW_FILE: &str = "papote.show_file";

/// The tool's description for the model.
pub const SHOW_FILE_DESCRIPTION: &str = "Show the person one or more files of your working \
folder as a card in the conversation: a screenshot you took, an image, a PDF or any file you \
made. Each path is relative to your working folder. The files are only shown to the person: \
you are not sent them back, and this is no way to read them yourself. At most 8 files per \
call (each under 50 MB, an image under 5 MB); an optional caption says what they are.";

/// Most characters of `caption`.
pub const CAPTION_MAX: usize = 500;

/// The result's first line once the card is shown.
pub const SHOWN: &str = "Shown to the person; the files were not sent to you.";

/// `data` of a `file` card: files shown to the person. Waits for nobody: no `status`, no
/// outcome.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[ts(export)]
pub struct FileCardData {
    /// What the agent said they are, at most 500 characters; absent when it said nothing.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub caption: Option<String>,
    /// The files, in the order the agent gave them.
    pub files: Vec<ShownFile>,
}

/// One file of a `file` card.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[ts(export)]
pub struct ShownFile {
    /// The attachment that keeps its bytes, of the card's conversation: fetch an image with
    /// `attachment.get`, any other file with `attachment.getFile`.
    pub attachment: AttachmentId,
    /// The file's name alone, without its folders.
    pub name: String,
    /// Its path as the agent gave it, relative to the working folder.
    pub path: String,
    /// Its content type: read from the bytes for an image (`image/png`, `image/jpeg`,
    /// `image/webp`, `image/gif`), guessed from the extension otherwise
    /// (`application/octet-stream` when unknown).
    pub mime: String,
    /// Its size in bytes.
    #[ts(type = "number")]
    pub bytes: u64,
    /// Whether it is an image the shell can draw.
    pub image: bool,
}

/// The `inputSchema` of `papote.show_file`.
pub fn show_file_schema() -> Value {
    json!({
        "type": "object",
        "additionalProperties": false,
        "required": ["paths"],
        "properties": {
            "paths": { "type": "array", "minItems": 1,
                "maxItems": ImageLimits::default().per_message,
                "items": { "type": "string", "minLength": 1 },
                "description": "Files to show, relative to your working folder." },
            "caption": { "type": "string", "maxLength": CAPTION_MAX,
                "description": "What the files are, for the person." }
        }
    })
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Input {
    paths: Vec<String>,
    #[serde(default)]
    caption: Option<String>,
}

/// A `papote.show_file` call, its paths checked in shape.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ShowFileCall {
    /// Each path as given, then cleaned (`/`-separated, plain names only).
    pub paths: Vec<(String, String)>,
    /// The caption, trimmed; `None` when empty.
    pub caption: Option<String>,
}

/// Reads a `papote.show_file` call, with `max_files` the most files in one call. The error
/// text goes to the model and names the path at fault.
pub fn parse_show_file(input: &Value, max_files: usize) -> Result<ShowFileCall, String> {
    let Input { paths, caption } =
        serde_json::from_value(input.clone()).map_err(|e| format!("invalid params: {e}"))?;
    if paths.is_empty() || paths.len() > max_files {
        return Err(format!(
            "invalid params: paths must hold 1 to {max_files} files, not {}",
            paths.len()
        ));
    }
    let caption = caption
        .map(|c| c.trim().to_owned())
        .filter(|c| !c.is_empty());
    if caption
        .as_ref()
        .is_some_and(|c| c.chars().count() > CAPTION_MAX)
    {
        return Err(format!(
            "invalid params: caption must be at most {CAPTION_MAX} characters"
        ));
    }
    let paths = paths
        .into_iter()
        .map(|given| clean_path(&given).map(|clean| (given, clean)))
        .collect::<Result<_, _>>()?;
    Ok(ShowFileCall { paths, caption })
}

/// `given` as a `/`-separated path of plain names below the working folder (`.` parts and
/// doubled separators dropped). Refused, naming it: an absolute path (a root, a drive, any `:`),
/// a `..` part, or nothing at all.
pub fn clean_path(given: &str) -> Result<String, String> {
    let refuse = |why: &str| Err(format!("{given}: {why}"));
    if given.starts_with(['/', '\\']) || given.contains(':') {
        return refuse(
            "an absolute path is not allowed, give a path relative to the working folder",
        );
    }
    let mut parts = Vec::new();
    for part in given.split(['/', '\\']) {
        match part {
            "" | "." => {}
            ".." => return refuse("a path may not go up with `..`"),
            plain if plain.chars().any(char::is_control) => {
                return refuse("the path holds a control character");
            }
            plain => parts.push(plain),
        }
    }
    if parts.is_empty() {
        return refuse("the path names no file");
    }
    Ok(parts.join("/"))
}

/// The content type of a file that is no image, guessed from its extension.
pub fn mime_of(name: &str) -> &'static str {
    let ext = name.rsplit_once('.').map(|(_, e)| e.to_ascii_lowercase());
    match ext.as_deref() {
        Some("pdf") => "application/pdf",
        Some("txt" | "log" | "md") => "text/plain",
        Some("csv") => "text/csv",
        Some("json") => "application/json",
        Some("html" | "htm") => "text/html",
        Some("xml") => "application/xml",
        Some("zip") => "application/zip",
        Some("svg") => "image/svg+xml",
        Some("mp4") => "video/mp4",
        Some("mp3") => "audio/mpeg",
        Some("wav") => "audio/wav",
        _ => "application/octet-stream",
    }
}

/// The card's plain text.
pub fn fallback(data: &FileCardData) -> String {
    let names: Vec<&str> = data.files.iter().map(|f| f.name.as_str()).collect();
    let mut text = format!("Files shown to the person: {}.", names.join(", "));
    if let Some(caption) = &data.caption {
        text.push(' ');
        text.push_str(caption);
    }
    text
}

/// The result the model reads once the card is shown: that it was, and each file.
pub fn shown_text(data: &FileCardData) -> String {
    let mut text = String::from(SHOWN);
    for f in &data.files {
        let size = u32::try_from(f.bytes).map_or_else(|_| format!("{} B", f.bytes), human_size);
        text.push_str(&format!("\n- {} ({}, {size})", f.path, f.mime));
    }
    text
}

/// Why a file could not be read from a folder.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum FolderReadError {
    /// No file of that name.
    #[error("no such file")]
    Missing,
    /// A folder, or something that is no regular file.
    #[error("it is a folder, not a file")]
    NotAFile,
    /// Once links are resolved, it leaves the folder.
    #[error("it resolves outside the working folder")]
    Outside,
    /// Over the limit.
    #[error("the file is {size} bytes, over the limit of {max}")]
    TooBig {
        /// Its size.
        size: u64,
        /// The limit.
        max: u64,
    },
    /// This server cannot read files (a test server, an embedding without a disk).
    #[error("showing files is not available here")]
    Unavailable,
    /// The disk failed.
    #[error("{0}")]
    Io(String),
}

/// Where `papote.show_file` reads the files: implemented on the disk by the server, in memory
/// by the fakes.
#[async_trait]
pub trait FolderFiles: Send + Sync {
    /// The bytes of `relative` (`/`-separated, plain names, see [`clean_path`]) inside
    /// `folder`. [`FolderReadError::Outside`] when it resolves outside `folder` once links
    /// are followed; [`FolderReadError::TooBig`] over `max_bytes`, before reading it whole.
    async fn read(
        &self,
        folder: &Path,
        relative: &str,
        max_bytes: u64,
    ) -> Result<Vec<u8>, FolderReadError>;
}

/// No disk: every read is [`FolderReadError::Unavailable`].
#[derive(Debug, Default, Clone, Copy)]
pub struct NoFolderFiles;

#[async_trait]
impl FolderFiles for NoFolderFiles {
    async fn read(&self, _: &Path, _: &str, _: u64) -> Result<Vec<u8>, FolderReadError> {
        Err(FolderReadError::Unavailable)
    }
}

#[cfg(test)]
#[path = "show_file_tests.rs"]
mod tests;
