//! The byte ring: the last raw output of a session, to resume a widget whose socket dropped
//! (`pty.attach { from }`) without a snapshot (wiki: Terminal widget, Attaching).

use std::collections::VecDeque;

/// The newest `capacity` bytes of a session's output, addressed by their offset in the whole
/// output since the session began (the `seq` of `pty.data`). The oldest bytes go first.
#[derive(Debug)]
pub(crate) struct ByteRing {
    bytes: VecDeque<u8>,
    capacity: usize,
    /// The offset of the byte after the last one: the count of bytes ever pushed.
    end: u64,
}

impl ByteRing {
    pub(crate) fn new(capacity: usize) -> Self {
        Self {
            bytes: VecDeque::new(),
            capacity: capacity.max(1),
            end: 0,
        }
    }

    /// Appends output, dropping the oldest bytes past the capacity.
    pub(crate) fn push(&mut self, chunk: &[u8]) {
        self.end += chunk.len() as u64;
        let keep = chunk.len().min(self.capacity);
        let chunk = &chunk[chunk.len() - keep..];
        let overflow = (self.bytes.len() + chunk.len()).saturating_sub(self.capacity);
        self.bytes.drain(..overflow);
        self.bytes.extend(chunk);
    }

    /// The offset the next byte will have.
    pub(crate) fn end(&self) -> u64 {
        self.end
    }

    /// The offset of the oldest byte still held.
    pub(crate) fn start(&self) -> u64 {
        self.end - self.bytes.len() as u64
    }

    /// The bytes from offset `from` to the end, or `None` when the ring no longer holds
    /// `from` (or it lies past the end): the caller then sends a snapshot.
    pub(crate) fn since(&self, from: u64) -> Option<Vec<u8>> {
        if from < self.start() || from > self.end {
            return None;
        }
        let skip = usize::try_from(from - self.start()).ok()?;
        Some(self.bytes.range(skip..).copied().collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_the_newest_bytes_by_their_offset() {
        let mut ring = ByteRing::new(8);
        ring.push(b"hello");
        assert_eq!(ring.since(0).as_deref(), Some(&b"hello"[..]));
        assert_eq!(ring.since(3).as_deref(), Some(&b"lo"[..]));
        ring.push(b" world");
        assert_eq!((ring.start(), ring.end()), (3, 11));
        assert_eq!(ring.since(3).as_deref(), Some(&b"lo world"[..]));
        assert_eq!(ring.since(11).as_deref(), Some(&b""[..]));
        assert_eq!(ring.since(2), None, "dropped: a snapshot instead");
        assert_eq!(ring.since(12), None, "past the end");
    }

    #[test]
    fn a_chunk_larger_than_the_ring_keeps_its_tail() {
        let mut ring = ByteRing::new(4);
        ring.push(b"ab");
        ring.push(b"0123456789");
        assert_eq!((ring.start(), ring.end()), (8, 12));
        assert_eq!(ring.since(8).as_deref(), Some(&b"6789"[..]));
    }
}
