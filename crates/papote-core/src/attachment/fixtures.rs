//! Image headers written by hand, for tests here and in other crates (feature `fakes`). Only
//! the bytes [`super::sniff`] reads are right; no decoder would draw them.

/// A PNG's signature and `IHDR` chunk for a `width`×`height` image.
pub fn png(width: u32, height: u32) -> Vec<u8> {
    let mut b = b"\x89PNG\r\n\x1a\n".to_vec();
    b.extend_from_slice(&13u32.to_be_bytes());
    b.extend_from_slice(b"IHDR");
    b.extend_from_slice(&width.to_be_bytes());
    b.extend_from_slice(&height.to_be_bytes());
    // Bit depth, colour type, compression, filter, interlace, then a CRC left at zero.
    b.extend_from_slice(&[8, 6, 0, 0, 0, 0, 0, 0, 0]);
    b
}

/// A JPEG with an `APP0` segment, then a baseline frame header for `width`×`height`.
pub fn jpeg(width: u16, height: u16) -> Vec<u8> {
    let mut b = vec![0xFF, 0xD8, 0xFF, 0xE0, 0x00, 0x10];
    b.extend_from_slice(b"JFIF\0\x01\x01\0\0\x01\0\x01\0\0");
    b.extend_from_slice(&[0xFF, 0xC0, 0x00, 0x11, 0x08]);
    b.extend_from_slice(&height.to_be_bytes());
    b.extend_from_slice(&width.to_be_bytes());
    b.extend_from_slice(&[0x03, 1, 0x22, 0, 2, 0x11, 1, 3, 0x11, 1]);
    b
}

/// A GIF89a header for a `width`×`height` logical screen.
pub fn gif(width: u16, height: u16) -> Vec<u8> {
    let mut b = b"GIF89a".to_vec();
    b.extend_from_slice(&width.to_le_bytes());
    b.extend_from_slice(&height.to_le_bytes());
    b.extend_from_slice(&[0, 0, 0]);
    b
}

/// A lossless WebP (`VP8L`) header for `width`×`height` (each 1 to 16384).
pub fn webp_lossless(width: u32, height: u32) -> Vec<u8> {
    let mut b = riff(b"VP8L");
    b.push(0x2F);
    let bits = (width - 1) | ((height - 1) << 14);
    b.extend_from_slice(&bits.to_le_bytes());
    b
}

/// A lossy WebP (`VP8 `) header for `width`×`height` (each below 16384).
pub fn webp_lossy(width: u16, height: u16) -> Vec<u8> {
    let mut b = riff(b"VP8 ");
    b.extend_from_slice(&[0, 0, 0, 0x9D, 0x01, 0x2A]);
    b.extend_from_slice(&width.to_le_bytes());
    b.extend_from_slice(&height.to_le_bytes());
    b
}

/// An extended WebP (`VP8X`) header for a `width`×`height` canvas.
pub fn webp_extended(width: u32, height: u32) -> Vec<u8> {
    let mut b = riff(b"VP8X");
    b.extend_from_slice(&[0, 0, 0, 0]);
    b.extend_from_slice(&(width - 1).to_le_bytes()[..3]);
    b.extend_from_slice(&(height - 1).to_le_bytes()[..3]);
    b
}

fn riff(chunk: &[u8; 4]) -> Vec<u8> {
    let mut b = b"RIFF\0\0\0\0WEBP".to_vec();
    b.extend_from_slice(chunk);
    b.extend_from_slice(&[0, 0, 0, 0]);
    b
}
