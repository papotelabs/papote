//! What an image is, read from its first bytes: its type and its size in pixels. Never from a
//! name or a declared type, which the sender controls. Only the four types the Anthropic API
//! takes are recognised; anything else (SVG included: scriptable, and no model API takes it)
//! is [`ImageRefusal::UnsupportedType`].

use super::{ImageMime, ImageRefusal};

/// An image's type and its size in pixels, as its header says. For a GIF, its logical screen,
/// which its first frame is drawn on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ImageFacts {
    /// Its type.
    pub mime: ImageMime,
    /// Width in pixels, at least 1.
    pub width: u32,
    /// Height in pixels, at least 1.
    pub height: u32,
}

/// The type and size of the image `bytes`. `UnsupportedType` when they start like none of the
/// four types; `Corrupt` when they do but the header is cut short or names a zero size.
pub fn sniff(bytes: &[u8]) -> Result<ImageFacts, ImageRefusal> {
    let (mime, size) = if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        (ImageMime::Png, png(bytes))
    } else if bytes.starts_with(&[0xFF, 0xD8, 0xFF]) {
        (ImageMime::Jpeg, jpeg(bytes))
    } else if bytes.starts_with(b"GIF87a") || bytes.starts_with(b"GIF89a") {
        (ImageMime::Gif, gif(bytes))
    } else if bytes.len() >= 12 && &bytes[..4] == b"RIFF" && &bytes[8..12] == b"WEBP" {
        (ImageMime::Webp, webp(bytes))
    } else {
        return Err(ImageRefusal::UnsupportedType);
    };
    match size {
        Some((width, height)) if width > 0 && height > 0 => Ok(ImageFacts {
            mime,
            width,
            height,
        }),
        _ => Err(ImageRefusal::Corrupt),
    }
}

fn be16(b: &[u8], at: usize) -> Option<u32> {
    let s = b.get(at..at + 2)?;
    Some(u32::from(u16::from_be_bytes([s[0], s[1]])))
}

fn le16(b: &[u8], at: usize) -> Option<u32> {
    let s = b.get(at..at + 2)?;
    Some(u32::from(u16::from_le_bytes([s[0], s[1]])))
}

fn le24(b: &[u8], at: usize) -> Option<u32> {
    let s = b.get(at..at + 3)?;
    Some(u32::from_le_bytes([s[0], s[1], s[2], 0]))
}

/// The `IHDR` chunk comes first: its length, its name, then width and height (big-endian).
fn png(b: &[u8]) -> Option<(u32, u32)> {
    if b.get(12..16)? != b"IHDR" {
        return None;
    }
    let w = u32::from_be_bytes(b.get(16..20)?.try_into().ok()?);
    let h = u32::from_be_bytes(b.get(20..24)?.try_into().ok()?);
    Some((w, h))
}

/// The logical screen's width and height follow the signature (little-endian).
fn gif(b: &[u8]) -> Option<(u32, u32)> {
    Some((le16(b, 6)?, le16(b, 8)?))
}

/// Walks the segments to the first start of frame (`SOF0`–`SOF15` but `DHT`, `JPG` and
/// `DAC`), whose height and width it reads. Scan data or the end before one: no size.
fn jpeg(b: &[u8]) -> Option<(u32, u32)> {
    let mut at = 2;
    loop {
        if *b.get(at)? != 0xFF {
            return None;
        }
        // Fill bytes: any number of 0xFF before the marker.
        while *b.get(at + 1)? == 0xFF {
            at += 1;
        }
        let marker = *b.get(at + 1)?;
        at += 2;
        match marker {
            // Markers with no length: TEM and the restart markers.
            0x01 | 0xD0..=0xD7 => continue,
            // End of image or start of scan before any frame header.
            0xD9 | 0xDA => return None,
            _ => {}
        }
        let len = usize::try_from(be16(b, at)?).ok()?;
        if len < 2 {
            return None;
        }
        let is_frame = matches!(marker, 0xC0..=0xCF) && !matches!(marker, 0xC4 | 0xC8 | 0xCC);
        if is_frame {
            // Length (2), precision (1), height (2), width (2).
            return Some((be16(b, at + 5)?, be16(b, at + 3)?));
        }
        at += len;
    }
}

/// The first chunk after `WEBP` says the format: lossy (`VP8 `), lossless (`VP8L`) or extended
/// (`VP8X`, whose canvas size is the image's).
fn webp(b: &[u8]) -> Option<(u32, u32)> {
    match b.get(12..16)? {
        b"VP8 " => {
            // Chunk header (8), frame tag (3), start code 9D 01 2A, then 14-bit sizes.
            if b.get(23..26)? != [0x9D, 0x01, 0x2A] {
                return None;
            }
            Some((le16(b, 26)? & 0x3FFF, le16(b, 28)? & 0x3FFF))
        }
        b"VP8L" => {
            // Chunk header (8), signature 0x2F, then width - 1 and height - 1 in 14 bits each.
            if *b.get(20)? != 0x2F {
                return None;
            }
            let bits = u32::from_le_bytes(b.get(21..25)?.try_into().ok()?);
            Some(((bits & 0x3FFF) + 1, ((bits >> 14) & 0x3FFF) + 1))
        }
        b"VP8X" => {
            // Chunk header (8), flags and reserved (4), then width - 1 and height - 1 in 24 bits.
            Some((le24(b, 24)? + 1, le24(b, 27)? + 1))
        }
        _ => None,
    }
}
