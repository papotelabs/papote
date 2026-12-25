//! Files of any type attached to a person's message. Unlike an image, a file is never sent to
//! the model inline: it is saved in the conversation's working folder, under
//! [`ATTACHMENTS_DIR`]`/<conversation id>/<name>`, and the message names its path
//! ([`attached_text`]), so the agent reads it with its own file tools, whatever the provider.
//!
//! Its bytes never enter the store, which keeps only its record (name, size, conversation,
//! message). While it is uploaded and until it is placed, they wait in Papote's data folder
//! ([`FileStaging`]), named by the attachment's id. A file is placed when the model can first
//! read its message: at the start of the turn, once a conversation's own working folder is
//! made (it may not exist when the first message is sent), and when a queued message is read
//! or handed to an outside agent. Placing moves it out of the staging folder.
//!
//! Nothing piles up in the staging folder: removing an unsent file deletes its staged bytes;
//! at start, the unsent ones older than [`super::UNSENT_KEPT_MS`] lose their record, then every
//! staged file whose record is gone (that purge, a conversation purged, a crash between two
//! writes) is deleted ([`crate::engine::Engine::purge_unsent_attachments`]).

use crate::ids::{AttachmentId, ConversationId, MessageId};
use crate::time::Timestamp;
use async_trait::async_trait;
use serde::{Deserialize, Serialize};
use std::path::Path;
use ts_rs::TS;

/// The folder, relative to a working folder and `/`-separated, under which each conversation's
/// files are placed in a folder named by its id.
pub const ATTACHMENTS_DIR: &str = ".papote/attachments";

/// Most bytes in one attached file: 50 MiB.
pub const FILE_MAX_BYTES: u32 = 50 * 1024 * 1024;

/// Most bytes in one uploaded part of a file: 4 MiB, 5.4 MiB in base64, well under the
/// WebSocket's 16 MiB frame.
pub const FILE_PART_MAX_BYTES: usize = 4 * 1024 * 1024;

/// Most files in one message.
pub const FILES_PER_MESSAGE: usize = 20;

/// Most characters in a placed file's name.
const NAME_MAX_CHARS: usize = 120;

/// Most UTF-8 bytes in a placed file's name: well under the 255 bytes of a file name on most
/// disks, so a collision suffix still fits.
const NAME_MAX_BYTES: usize = 200;

/// Most UTF-8 bytes of a file name on disk ([`unique_name`] never goes over).
const NAME_DISK_MAX_BYTES: usize = 255;

/// What the shell is told of an attached file (`attachment.addFile`'s result).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct FileAttachmentInfo {
    /// Its id.
    pub id: AttachmentId,
    /// The name it is placed under: the uploaded name made safe ([`safe_name`]) and unique in
    /// its conversation ([`unique_name`]). It may differ from the name the shell gave.
    pub name: String,
    /// Size in bytes, as announced before the upload; at most [`FILE_MAX_BYTES`].
    pub size: u32,
    /// Where it is placed, relative to the conversation's working folder, `/`-separated:
    /// `.papote/attachments/<conversation id>/<name>`.
    pub path: String,
}

/// An attached file as the store keeps it: its record, never its bytes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileAttachment {
    /// What the shell is told of it.
    pub info: FileAttachmentInfo,
    /// The conversation it was uploaded to; it is sent only there.
    pub conversation: ConversationId,
    /// The message that sent it; `None` while unsent.
    pub message: Option<MessageId>,
    /// When its upload began.
    pub created_at: Timestamp,
}

/// `[file attached: report.pdf (120 KB), saved at .papote/attachments/c_x/report.pdf in the
/// working folder]`: what a model gets for an attached file, in place of its bytes.
pub fn attached_text(name: &str, size: u32, path: &str) -> String {
    format!(
        "[file attached: {name} ({}), saved at {path} in the working folder]",
        human_size(size)
    )
}

/// `120 KB`: a size for people and models.
pub fn human_size(bytes: u32) -> String {
    const KIB: u32 = 1024;
    if bytes < KIB {
        format!("{bytes} B")
    } else if bytes < KIB * KIB {
        format!("{} KB", bytes.div_ceil(KIB))
    } else {
        format!("{:.1} MB", f64::from(bytes) / f64::from(KIB * KIB))
    }
}

/// `.papote/attachments/<conv>/<name>`: where a file of `conv` named `name` is placed.
pub fn placed_path(conv: &ConversationId, name: &str) -> String {
    format!("{ATTACHMENTS_DIR}/{conv}/{name}")
}

/// A name that is one plain file name on every system: the last part of `raw` after any `/`
/// or `\`, without control characters and the characters Windows refuses, without trailing
/// dots and spaces, never a device name of Windows (`CON`, `LPT1`…), at most 120 characters
/// (its extension kept); `file` when nothing is left. It can never be `.`, `..` or a path.
pub fn safe_name(raw: &str) -> String {
    let last = raw.rsplit(['/', '\\']).next().unwrap_or_default();
    let cleaned: String = last
        .chars()
        .map(|c| {
            if c.is_control() || matches!(c, '<' | '>' | ':' | '"' | '|' | '?' | '*') {
                '_'
            } else {
                c
            }
        })
        .collect();
    let trimmed = cleaned.trim_start().trim_end_matches(['.', ' ']);
    if trimmed.is_empty() {
        return "file".to_owned();
    }
    let mut name = shorten(trimmed);
    let stem = name.split('.').next().unwrap_or_default().trim_end();
    if is_device_name(stem) {
        name.insert(0, '_');
    }
    name
}

/// The start of `text`, at most `chars` characters and `bytes` UTF-8 bytes.
fn cut(text: &str, chars: usize, bytes: usize) -> &str {
    let end = text
        .char_indices()
        .take(chars)
        .map(|(i, c)| i + c.len_utf8())
        .take_while(|end| *end <= bytes)
        .last()
        .unwrap_or(0);
    &text[..end]
}

/// `name` cut to [`NAME_MAX_CHARS`] characters and [`NAME_MAX_BYTES`] bytes, its extension kept
/// when it is short, with no trailing dot or space left by the cut; `file` when nothing is left.
fn shorten(name: &str) -> String {
    if name.chars().count() <= NAME_MAX_CHARS && name.len() <= NAME_MAX_BYTES {
        return name.to_owned();
    }
    let (stem, ext) = split_extension(name);
    let short = if ext.chars().count() > 20 || ext.len() > 60 {
        cut(name, NAME_MAX_CHARS, NAME_MAX_BYTES).to_owned()
    } else {
        let stem = cut(
            stem,
            NAME_MAX_CHARS - ext.chars().count(),
            NAME_MAX_BYTES - ext.len(),
        );
        format!("{stem}{ext}")
    };
    let short = short.trim_end_matches(['.', ' ']);
    if short.is_empty() {
        "file".to_owned()
    } else {
        short.to_owned()
    }
}

/// Whether Windows reads `stem` as a device rather than a file, whatever its extension.
fn is_device_name(stem: &str) -> bool {
    let upper = stem.to_ascii_uppercase();
    matches!(
        upper.as_str(),
        "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$"
    ) || ((upper.starts_with("COM") || upper.starts_with("LPT"))
        && upper.len() == 4
        && upper[3..].chars().all(|c| c.is_ascii_digit()))
}

/// `("report", ".pdf")`; no extension for a name whose only dot leads it (`.env`).
fn split_extension(name: &str) -> (&str, &str) {
    match name.rfind('.') {
        Some(i) if i > 0 => name.split_at(i),
        _ => (name, ""),
    }
}

/// `name`, or `report-2.pdf`, `report-3.pdf`… the first that `taken` does not hold. Names are
/// compared without case, as Windows and macOS do.
pub fn unique_name<'a>(name: &str, taken: impl IntoIterator<Item = &'a str>) -> String {
    let taken: std::collections::HashSet<String> =
        taken.into_iter().map(str::to_lowercase).collect();
    if !taken.contains(&name.to_lowercase()) {
        return name.to_owned();
    }
    let (stem, ext) = split_extension(name);
    (2u32..)
        .map(|n| {
            let suffix = format!("-{n}{ext}");
            let room = NAME_DISK_MAX_BYTES.saturating_sub(suffix.len());
            format!("{}{suffix}", cut(stem, usize::MAX, room))
        })
        .find(|candidate| !taken.contains(&candidate.to_lowercase()))
        .unwrap_or_else(|| name.to_owned())
}

/// Why the staging folder failed.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum StagingError {
    /// This server keeps no staging folder (a test server, an embedding without one).
    #[error("attaching files is not available here")]
    Unavailable,
    /// A part did not start where the bytes received so far end.
    #[error("the part starts at byte {offset}, but {received} bytes were received")]
    WrongOffset {
        /// Where the part said it starts.
        offset: u64,
        /// The bytes received so far.
        received: u64,
    },
    /// The place to write is not a folder inside the working folder.
    #[error("the file's place is not inside the working folder: {0}")]
    Outside(String),
    /// The disk failed.
    #[error("{0}")]
    Io(String),
}

/// Where an attached file's bytes wait in Papote's data folder, named by its id, until it is
/// placed in its conversation's working folder. Implemented on the disk by the server; in
/// memory by the fakes.
#[async_trait]
pub trait FileStaging: Send + Sync {
    /// Starts an empty staged file for `id`, replacing any.
    async fn create(&self, id: &AttachmentId) -> Result<(), StagingError>;
    /// Appends `bytes` at `offset`, which must be the length received so far
    /// ([`StagingError::WrongOffset`] otherwise). Returns the new length.
    async fn append(
        &self,
        id: &AttachmentId,
        offset: u64,
        bytes: Vec<u8>,
    ) -> Result<u64, StagingError>;
    /// The length received so far; `None` when nothing is staged for `id`.
    async fn len(&self, id: &AttachmentId) -> Result<Option<u64>, StagingError>;
    /// Deletes what is staged for `id`; nothing staged is no error.
    async fn remove(&self, id: &AttachmentId) -> Result<(), StagingError>;
    /// Moves what is staged for `id` to `relative` (`/`-separated, made of plain names only)
    /// inside `folder`, making its parent folders and replacing a file there. Refused when
    /// the place would leave `folder`. `Ok(false)` when nothing is staged (placed already).
    async fn place(
        &self,
        id: &AttachmentId,
        folder: &Path,
        relative: &str,
    ) -> Result<bool, StagingError>;
    /// Up to `max` bytes of what is staged for `id`, from `offset`; empty at or past the end,
    /// `None` when nothing is staged. Reads a file kept for a `file` card
    /// (`papote.show_file`), which is never placed.
    async fn read(
        &self,
        id: &AttachmentId,
        offset: u64,
        max: usize,
    ) -> Result<Option<Vec<u8>>, StagingError>;
    /// The ids of every staged file, for the sweep at start. A file of the folder whose name
    /// is no attachment id is not listed (nor touched).
    async fn staged(&self) -> Result<Vec<AttachmentId>, StagingError>;
}

/// No staging folder: every new file is refused ([`StagingError::Unavailable`]); nothing is
/// ever staged, so nothing is placed or swept.
#[derive(Debug, Default, Clone, Copy)]
pub struct NoFileStaging;

#[async_trait]
impl FileStaging for NoFileStaging {
    async fn create(&self, _: &AttachmentId) -> Result<(), StagingError> {
        Err(StagingError::Unavailable)
    }
    async fn append(&self, _: &AttachmentId, _: u64, _: Vec<u8>) -> Result<u64, StagingError> {
        Err(StagingError::Unavailable)
    }
    async fn len(&self, _: &AttachmentId) -> Result<Option<u64>, StagingError> {
        Ok(None)
    }
    async fn remove(&self, _: &AttachmentId) -> Result<(), StagingError> {
        Ok(())
    }
    async fn place(&self, _: &AttachmentId, _: &Path, _: &str) -> Result<bool, StagingError> {
        Ok(false)
    }
    async fn read(
        &self,
        _: &AttachmentId,
        _: u64,
        _: usize,
    ) -> Result<Option<Vec<u8>>, StagingError> {
        Ok(None)
    }
    async fn staged(&self) -> Result<Vec<AttachmentId>, StagingError> {
        Ok(Vec::new())
    }
}

/// Whether `relative` is a `/`-separated path of plain names only: no root, drive, `.` or `..`,
/// no `\` or `:`, no empty part. The disk staging checks it before it writes anything.
pub fn is_plain_relative(relative: &str) -> bool {
    !relative.is_empty()
        && relative.split('/').all(|part| {
            !part.is_empty() && part != "." && part != ".." && !part.contains(['\\', ':'])
        })
}

#[cfg(test)]
#[path = "file_tests.rs"]
mod tests;
