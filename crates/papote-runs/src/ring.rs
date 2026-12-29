//! The log ring: a run's newest output, as chunks addressed by a byte cursor (wiki: Runner
//! plugin, Logs and history).
//!
//! The cursor is the offset, in UTF-8 bytes, of a place in everything the run ever wrote. A
//! reader keeps the cursor a read gave back and resumes from it: after a plugin's restart, a
//! dropped connection or a slow tick it gets exactly what came after, and, when the ring has
//! dropped some of that meanwhile, how many bytes it missed.

use papote_core::time::Timestamp;
use serde::Serialize;
use std::collections::VecDeque;

/// Where a chunk came from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Stream {
    /// The program's standard output.
    Stdout,
    /// The program's standard error.
    Stderr,
    /// A line of the core's: the command line at the start, at the end a sentence saying how
    /// the run ended ("The script failed with exit code 3.").
    System,
}

/// A piece of output, as read from one pipe, in the order of arrival.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Chunk {
    /// Its pipe.
    pub stream: Stream,
    /// When it was read.
    pub ts: Timestamp,
    /// The text: invalid UTF-8 replaced by U+FFFD, escape sequences kept (the log widget reads
    /// ANSI colours).
    pub text: String,
}

/// What a read of the ring gives back.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct LogRead {
    /// The chunks after the cursor, in order; the first may be the tail of a chunk the
    /// previous read cut.
    pub chunks: Vec<Chunk>,
    /// Where the next read starts.
    pub cursor: u64,
    /// Bytes between the cursor asked for and the oldest one the ring still held: dropped
    /// before this reader saw them. The plugin shows them as "N bytes dropped".
    pub dropped: u64,
}

/// What a chunk costs in memory besides its text: its slot in the ring (offset, stream,
/// timestamp, `String` header, about 56 bytes) and the allocator's bookkeeping. Counted so
/// that a program printing a byte at a time cannot hold many times `logRingMiB` in slots.
pub(crate) const CHUNK_OVERHEAD: usize = 64;

/// A run's newest output, within `capacity` bytes of memory: each chunk's text plus
/// [`CHUNK_OVERHEAD`]. Whole chunks but the oldest, which may be cut at a character boundary;
/// the newest chunk is never dropped whole, so a ring smaller than one chunk keeps its tail.
#[derive(Debug)]
pub(crate) struct LogRing {
    /// Each chunk with the offset of its first byte.
    chunks: VecDeque<(u64, Chunk)>,
    capacity: usize,
    /// What each chunk costs besides its text.
    overhead: usize,
    /// The bytes of text held: the cursor of the oldest is `end - held`.
    held: usize,
    /// The offset after the last byte: every byte ever pushed.
    end: u64,
    /// Every byte dropped from the front, for the run's `dropped`.
    dropped: u64,
}

impl LogRing {
    pub(crate) fn new(capacity: usize) -> Self {
        Self::with_overhead(capacity, CHUNK_OVERHEAD)
    }

    /// A ring counting `overhead` bytes per chunk: 0 makes `capacity` a count of text bytes.
    fn with_overhead(capacity: usize, overhead: usize) -> Self {
        Self {
            chunks: VecDeque::new(),
            capacity: capacity.max(4),
            overhead,
            held: 0,
            end: 0,
            dropped: 0,
        }
    }

    /// The memory the ring counts: its text and each chunk's overhead.
    fn used(&self) -> usize {
        self.held + self.chunks.len() * self.overhead
    }

    /// Appends a chunk, dropping the oldest output past the capacity. An empty one is ignored.
    pub(crate) fn push(&mut self, mut chunk: Chunk) {
        if chunk.text.is_empty() {
            return;
        }
        // What is counted is the text's length: no spare capacity is held beyond it.
        chunk.text.shrink_to_fit();
        let start = self.end;
        self.end += chunk.text.len() as u64;
        self.held += chunk.text.len();
        self.chunks.push_back((start, chunk));
        while self.used() > self.capacity {
            let over = self.used() - self.capacity;
            let newest = self.chunks.len() == 1;
            let Some((first_start, first)) = self.chunks.front_mut() else {
                break;
            };
            let cut = if newest {
                // The newest keeps at least its last character, whatever the overhead.
                let last = floor_boundary(&first.text, first.text.len().saturating_sub(1));
                ceil_boundary(&first.text, over).min(last)
            } else if first.text.len() <= over {
                first.text.len()
            } else {
                ceil_boundary(&first.text, over)
            };
            self.held -= cut;
            self.dropped += cut as u64;
            if cut == first.text.len() {
                self.chunks.pop_front();
            } else {
                first.text.drain(..cut);
                *first_start += cut as u64;
                if newest {
                    break;
                }
            }
        }
    }

    /// The offset the next byte will have: the log's size so far.
    pub(crate) fn end(&self) -> u64 {
        self.end
    }

    /// Every byte dropped so far.
    pub(crate) fn dropped(&self) -> u64 {
        self.dropped
    }

    /// The output from `cursor`, at most about `max_bytes` of it (at least one character when
    /// there is any). A cursor before the ring's start reads from the start and counts the
    /// gap as dropped; one past the end, or inside a character, is moved to the next place a
    /// read can start.
    pub(crate) fn read(&self, cursor: u64, max_bytes: usize) -> LogRead {
        let start = self.end - self.held as u64;
        let dropped = start.saturating_sub(cursor);
        let mut at = cursor.clamp(start, self.end);
        let mut chunks = Vec::new();
        let mut budget = max_bytes.max(1);
        // Readers poll near the end of a ring of many chunks: the first one to read is found
        // by halving, not by walking from the front.
        let first = self
            .chunks
            .partition_point(|(offset, chunk)| offset + chunk.text.len() as u64 <= at);
        for (offset, chunk) in self.chunks.range(first..) {
            if budget == 0 {
                break;
            }
            let skip = usize::try_from(at - offset).unwrap_or(0);
            let skip = ceil_boundary(&chunk.text, skip);
            let rest = &chunk.text[skip..];
            let take = if rest.len() <= budget {
                rest.len()
            } else {
                floor_boundary(rest, budget).max(ceil_boundary(rest, 1))
            };
            if take == 0 {
                break;
            }
            chunks.push(Chunk {
                stream: chunk.stream,
                ts: chunk.ts,
                text: rest[..take].to_owned(),
            });
            at = offset + (skip + take) as u64;
            budget = budget.saturating_sub(take);
        }
        LogRead {
            chunks,
            cursor: at,
            dropped,
        }
    }
}

/// The first character boundary of `text` at or after `at`.
fn ceil_boundary(text: &str, at: usize) -> usize {
    (at..=text.len())
        .find(|&i| text.is_char_boundary(i))
        .unwrap_or(text.len())
}

/// The last character boundary of `text` at or before `at`.
fn floor_boundary(text: &str, at: usize) -> usize {
    (0..=at.min(text.len()))
        .rev()
        .find(|&i| text.is_char_boundary(i))
        .unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn out(text: &str) -> Chunk {
        Chunk {
            stream: Stream::Stdout,
            ts: Timestamp(1),
            text: text.to_owned(),
        }
    }

    fn text(read: &LogRead) -> String {
        read.chunks.iter().map(|c| c.text.as_str()).collect()
    }

    #[test]
    fn a_reader_resumes_from_its_cursor() {
        let mut ring = LogRing::with_overhead(1024, 0);
        ring.push(out("hello "));
        let first = ring.read(0, 1024);
        assert_eq!(
            (text(&first), first.cursor, first.dropped),
            ("hello ".into(), 6, 0)
        );
        ring.push(Chunk {
            stream: Stream::Stderr,
            ..out("world")
        });
        let second = ring.read(first.cursor, 1024);
        assert_eq!(text(&second), "world");
        assert_eq!(second.chunks[0].stream, Stream::Stderr);
        assert_eq!(second.cursor, 11);
        assert!(ring.read(11, 1024).chunks.is_empty(), "nothing new");
        assert_eq!(ring.read(99, 1024).cursor, 11, "past the end: the end");
    }

    #[test]
    fn overflow_drops_the_oldest_and_a_late_reader_is_told_how_much() {
        let mut ring = LogRing::with_overhead(10, 0);
        ring.push(out("aaaa"));
        ring.push(out("bbbb"));
        ring.push(out("cccc"));
        assert_eq!((ring.end(), ring.dropped()), (12, 2));
        let read = ring.read(0, 1024);
        assert_eq!(
            text(&read),
            "aabbbbcccc",
            "the oldest chunk cut, not lost whole"
        );
        assert_eq!((read.cursor, read.dropped), (12, 2));
        ring.push(out("0123456789abcdef"));
        let read = ring.read(12, 1024);
        assert_eq!(
            text(&read),
            "6789abcdef",
            "a chunk larger than the ring keeps its tail"
        );
        assert_eq!(read.dropped, 6);
    }

    #[test]
    fn a_read_is_cut_at_the_budget_on_a_character_boundary() {
        let mut ring = LogRing::with_overhead(1024, 0);
        ring.push(out("ab"));
        ring.push(out("ééé"));
        let read = ring.read(0, 5);
        assert_eq!(
            text(&read),
            "abé",
            "é is two bytes: the third would pass the budget"
        );
        assert_eq!(read.cursor, 4);
        let rest = ring.read(read.cursor, 1024);
        assert_eq!(text(&rest), "éé");
        let tiny = ring.read(4, 1);
        assert_eq!(text(&tiny), "é", "at least one character");
        let inside = ring.read(3, 1024);
        assert_eq!(
            text(&inside),
            "éé",
            "a cursor inside a character moves to the next"
        );
    }

    #[test]
    fn the_cut_of_the_oldest_chunk_keeps_whole_characters() {
        let mut ring = LogRing::with_overhead(4, 0);
        ring.push(out("éé"));
        ring.push(out("x"));
        let read = ring.read(0, 1024);
        assert_eq!(text(&read), "éx");
        assert_eq!(read.dropped, 2);
    }

    #[test]
    fn tiny_chunks_are_charged_their_overhead() {
        let capacity = 64 * 1024;
        let mut ring = LogRing::new(capacity);
        for _ in 0..100_000 {
            ring.push(out("x"));
        }
        let per_chunk = 1 + CHUNK_OVERHEAD;
        assert_eq!(
            ring.chunks.len(),
            capacity / per_chunk,
            "slots bounded by the capacity"
        );
        assert!(ring.used() <= capacity);
        let read = ring.read(0, usize::MAX);
        assert_eq!(read.dropped, 100_000 - (capacity / per_chunk) as u64);
        assert_eq!(read.cursor, 100_000);
    }

    #[test]
    fn a_ring_smaller_than_a_chunk_keeps_the_newest_tail() {
        let mut ring = LogRing::new(16);
        ring.push(out("abc"));
        ring.push(out("déf"));
        let read = ring.read(0, 1024);
        assert_eq!(text(&read), "f", "the newest chunk's last character");
        assert_eq!((read.cursor, read.dropped), (7, 6));
    }

    #[test]
    fn a_read_from_the_middle_of_many_chunks_starts_at_its_chunk() {
        let mut ring = LogRing::with_overhead(1 << 20, 0);
        for i in 0..1000 {
            ring.push(out(&format!("{:03}", i % 1000)));
        }
        let read = ring.read(1500, 6);
        assert_eq!(text(&read), "500501");
        assert_eq!(read.cursor, 1506);
        assert_eq!(text(&ring.read(1501, 2)), "00", "inside a chunk");
    }
}
