//! PDFs in the Files tab: which files the tab shows with `ui-pdf`, and `file.pdf { path, offset,
//! length }`, the handler the shell calls for the document's bytes a slice at a time
//! (packages/plugin/src/pdf.ts, `PdfChunk`). The agent's `read` is unchanged (a binary file refused).
//!
//! A file is a PDF by its first bytes, `%PDF-`, never by its name. A slice is read alone (a seek,
//! then at most `length` bytes): the whole file is never held, and a file over [`MAX_PDF_BYTES`]
//! is refused from its size, before any read.

use crate::image::{base64, mb, refused};
use crate::workspace::{Hasher, Workspace, io_error};
use papote_plugin_sdk::{Args, RpcError};
use serde_json::{Value, json};
use std::io::{Read, Seek, SeekFrom};

/// The largest PDF shown, in bytes: the SDK's `MAX_PDF_BYTES` (64 MiB).
pub const MAX_PDF_BYTES: u64 = 67_108_864;

/// The most bytes one call answers: the SDK's `PDF_CHUNK_BYTES` (2 MiB), whose base64 keeps the
/// answer under the plugin channel's 4 MiB line.
pub const PDF_CHUNK_BYTES: u64 = 2_097_152;

/// A PDF's first bytes.
const MAGIC: &[u8] = b"%PDF-";

/// Whether `head` starts a PDF document.
pub fn is_pdf(head: &[u8]) -> bool {
    head.starts_with(MAGIC)
}

/// The version (decision 16's SHA-256) of the PDF at `path` while it is within `cap` bytes, else
/// `None`. One open file gives both the size and the bytes, and at most `cap + 1` bytes are read:
/// a file replaced or grown past the cap after its size was checked is refused, not read whole.
pub fn version(path: &std::path::Path, cap: u64) -> std::io::Result<Option<String>> {
    let file = std::fs::File::open(path)?;
    if file.metadata()?.len() > cap {
        return Ok(None);
    }
    let mut hasher = Hasher::default();
    let mut reader = file.take(cap + 1);
    let (mut seen, mut buf) = (0u64, vec![0u8; 64 * 1024]);
    loop {
        let n = match reader.read(&mut buf) {
            Ok(0) => break,
            Ok(n) => n,
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
            Err(e) => return Err(e),
        };
        seen += n as u64;
        if seen > cap {
            return Ok(None);
        }
        hasher.update(&buf[..n]);
    }
    Ok(Some(hasher.finish()))
}

/// `file.pdf { path, offset, length }`: `{ data, size }`, `data` the file's bytes from `offset`,
/// at most `length` (1 to [`PDF_CHUNK_BYTES`]) of them, in padded base64; `size` the file's
/// length. At or past the end, `data` is empty (the shell's `size` check then says `changed` when
/// the file shrank). Refuses a folder or a file that does not start with `%PDF-` (`not-pdf`), one
/// over [`MAX_PDF_BYTES`] (`too-large`, before reading it), and bad params (-32602).
pub fn pdf(ws: &Workspace, params: &Value) -> Result<Value, RpcError> {
    let args = Args::new(params);
    args.only_for(&["path", "offset", "length"], "this handler").map_err(RpcError::invalid_params)?;
    let path = args.string("path").map_err(RpcError::invalid_params)?;
    let offset = args.int("offset", 0..=MAX_PDF_BYTES).map_err(RpcError::invalid_params)?;
    let length = args.int("length", 1..=PDF_CHUNK_BYTES).map_err(RpcError::invalid_params)?;
    let t = ws.resolve(path)?;
    let rel = t.rel.as_str();
    let meta = std::fs::metadata(&t.abs).map_err(|e| io_error(rel, &e))?;
    if !meta.is_file() {
        return Err(refused("not-pdf", format!("{rel} is not a file")));
    }
    let size = meta.len();
    if size > MAX_PDF_BYTES {
        return Err(refused("too-large", format!("{rel} is over {} MB, too large to show", mb(MAX_PDF_BYTES))));
    }
    let mut file = std::fs::File::open(&t.abs).map_err(|e| io_error(rel, &e))?;
    let mut magic = Vec::with_capacity(MAGIC.len());
    (&mut file).take(MAGIC.len() as u64).read_to_end(&mut magic).map_err(|e| io_error(rel, &e))?;
    if !is_pdf(&magic) {
        return Err(refused("not-pdf", format!("{rel} is not a PDF document")));
    }
    // Never more than the size answered: a file that grew since is cut there, and the next
    // `file.info` gives its new version.
    let want = length.min(size.saturating_sub(offset));
    let mut bytes = Vec::with_capacity(want as usize);
    if want > 0 {
        file.seek(SeekFrom::Start(offset)).map_err(|e| io_error(rel, &e))?;
        file.take(want).read_to_end(&mut bytes).map_err(|e| io_error(rel, &e))?;
    }
    Ok(json!({ "data": base64(&bytes), "size": size }))
}
