//! Gives a finished recording its length. Chrome's MediaRecorder writes WebM with no `Duration`
//! in `Segment > Info`, so a player can neither show the length nor seek. [`patch_file`] copies
//! the recording to its final place with that element set to the measured length.
//!
//! Only the head of the file is read and rewritten: the `Info` element grows (its size, and the
//! `Segment`'s when it is known, are written again) and the rest of the file, the clusters, is
//! streamed unchanged. A `Segment` of unknown size (what a live recording has) stays so. The
//! `SeekHead` positions after `Info` would shift, but a live recording has none.

use std::path::Path;
use tokio::io::{AsyncReadExt, AsyncWriteExt};

const EBML_HEADER: u32 = 0x1A45_DFA3;
const SEGMENT: u32 = 0x1853_8067;
const INFO: u32 = 0x1549_A966;
const CLUSTER: u32 = 0x1F43_B675;
const TIMECODE_SCALE: u32 = 0x2A_D7B1;
const DURATION: u32 = 0x4489;
/// Nanoseconds per timecode unit when `Info` says nothing.
const DEFAULT_SCALE: u64 = 1_000_000;
/// How much of the file's head is searched for `Info`.
const MAX_HEAD: usize = 64 * 1024;

/// An element's ID (its marker bits kept) at `at`: the value and its length.
fn read_id(b: &[u8], at: usize) -> Option<(u32, usize)> {
    let first = *b.get(at)?;
    let len = first.leading_zeros() as usize + 1;
    if len > 4 {
        return None;
    }
    let bytes = b.get(at..at + len)?;
    Some((bytes.iter().fold(0, |v, &x| (v << 8) | u32::from(x)), len))
}

/// An element's size at `at`: `None` for unknown, with the length of its field.
fn read_size(b: &[u8], at: usize) -> Option<(Option<u64>, usize)> {
    let first = *b.get(at)?;
    let len = first.leading_zeros() as usize + 1;
    if len > 8 {
        return None;
    }
    let bytes = b.get(at..at + len)?;
    let mut value = u64::from(first) & ((1u64 << (8 - len)) - 1);
    for &x in &bytes[1..] {
        value = (value << 8) | u64::from(x);
    }
    let unknown = value == (1u64 << (7 * len)) - 1;
    Some(((!unknown).then_some(value), len))
}

/// `value` as a size field of `min_len` bytes at least, wider when it does not fit.
fn encode_size(value: u64, min_len: usize) -> Option<Vec<u8>> {
    let mut len = min_len.max(1);
    while len <= 8 && value >= (1u64 << (7 * len)) - 1 {
        len += 1;
    }
    if len > 8 {
        return None;
    }
    let marked = value | (1u64 << (7 * len));
    Some(marked.to_be_bytes()[8 - len..].to_vec())
}

/// One element of `b` from `at`: its ID, where its payload starts and ends, its size field's
/// length. Refuses an unknown size and an element past the end of `b`.
fn element(b: &[u8], at: usize) -> Result<(u32, usize, usize, usize), String> {
    let (id, id_len) = read_id(b, at).ok_or("a malformed element ID")?;
    let (size, size_len) = read_size(b, at + id_len).ok_or("a malformed element size")?;
    let size = size.ok_or("an element of unknown size")?;
    let start = at + id_len + size_len;
    let end = usize::try_from(size)
        .ok()
        .and_then(|n| start.checked_add(n))
        .filter(|&end| end <= b.len())
        .ok_or("an element past the end of the file's head")?;
    Ok((id, start, end, size_len))
}

/// The head of a file rewritten: `bytes` replace its first `consumed` bytes.
#[derive(Debug, PartialEq)]
pub(crate) struct Patched {
    pub(crate) bytes: Vec<u8>,
    pub(crate) consumed: usize,
}

/// `head` (the start of a WebM file) with `Info`'s `Duration` set to `duration_ms`, or why it
/// cannot be: not WebM, no `Info` before the first cluster, an element of unknown size on the
/// way, or `Info` not wholly in `head`.
pub(crate) fn with_duration(head: &[u8], duration_ms: f64) -> Result<Patched, String> {
    let (id, _, mut pos, _) = element(head, 0)?;
    if id != EBML_HEADER {
        return Err("not an EBML file".into());
    }
    let (id, id_len) = read_id(head, pos).ok_or("no Segment")?;
    if id != SEGMENT {
        return Err("no Segment after the EBML header".into());
    }
    let size_at = pos + id_len;
    let (segment_size, size_len) = read_size(head, size_at).ok_or("a malformed Segment size")?;
    let segment_start = size_at + size_len;
    pos = segment_start;
    let (info_at, info_start, info_end, info_size_len) = loop {
        let (id, start, end, size_len) = element(head, pos)?;
        match id {
            INFO => break (pos, start, end, size_len),
            CLUSTER => return Err("no Info before the first Cluster".into()),
            _ => pos = end,
        }
    };
    let mut kept = Vec::new();
    let mut scale = DEFAULT_SCALE;
    let mut at = info_start;
    while at < info_end {
        let (id, start, end, _) = element(&head[..info_end], at)?;
        if id == TIMECODE_SCALE && end - start <= 8 {
            scale = head[start..end]
                .iter()
                .fold(0, |v, &x| (v << 8) | u64::from(x));
        }
        if id != DURATION {
            kept.extend_from_slice(&head[at..end]);
        }
        at = end;
    }
    if scale == 0 {
        return Err("a timecode scale of zero".into());
    }
    let units = duration_ms * 1_000_000.0 / scale as f64;
    kept.extend_from_slice(&[0x44, 0x89, 0x88]);
    kept.extend_from_slice(&units.to_be_bytes());
    let info_id_len = info_start - info_size_len - info_at;
    let size_field = encode_size(kept.len() as u64, info_size_len).ok_or("Info is too big")?;
    let old_total = info_end - info_at;
    let new_total = info_id_len + size_field.len() + kept.len();
    let mut bytes = head[..size_at].to_vec();
    match segment_size {
        Some(size) => {
            let grown = size + new_total as u64 - old_total as u64;
            bytes.extend(encode_size(grown, size_len).ok_or("the Segment is too big")?);
        }
        None => bytes.extend_from_slice(&head[size_at..segment_start]),
    }
    bytes.extend_from_slice(&head[segment_start..info_at + info_id_len]);
    bytes.extend(size_field);
    bytes.extend(kept);
    Ok(Patched {
        bytes,
        consumed: info_end,
    })
}

/// Copies the recording `from` to `to` with its `Duration` set, and removes `from`. Returns the
/// size of `to`. On a failure `to` is not left behind: the caller keeps `from`.
pub(crate) async fn patch_file(from: &Path, to: &Path, duration_ms: u32) -> Result<u64, String> {
    let at = |e: std::io::Error| format!("{}: {e}", from.display());
    let mut source = tokio::fs::File::open(from).await.map_err(at)?;
    let mut head = Vec::new();
    (&mut source)
        .take(MAX_HEAD as u64)
        .read_to_end(&mut head)
        .await
        .map_err(at)?;
    let patched = with_duration(&head, f64::from(duration_ms))?;
    let copied = async {
        let mut out = tokio::fs::File::create(to).await?;
        out.write_all(&patched.bytes).await?;
        out.write_all(&head[patched.consumed..]).await?;
        tokio::io::copy(&mut source, &mut out).await?;
        out.flush().await?;
        std::io::Result::Ok(())
    };
    if let Err(e) = copied.await {
        let _ = tokio::fs::remove_file(to).await;
        return Err(format!("{}: {e}", to.display()));
    }
    let size = tokio::fs::metadata(to).await.map(|m| m.len());
    let size = size.map_err(|e| format!("{}: {e}", to.display()))?;
    let _ = tokio::fs::remove_file(from).await;
    Ok(size)
}

#[cfg(test)]
#[path = "webm_duration_tests.rs"]
mod tests;
