//! Text from a pipe: bytes read in pieces, a character cut between two reads put back
//! together.

/// Turns the bytes of one pipe into text, read after read. Invalid UTF-8 becomes U+FFFD; the
/// up to three bytes of a character the read cut are kept for the next one.
#[derive(Debug, Default)]
pub(crate) struct Utf8Pieces {
    carry: Vec<u8>,
}

impl Utf8Pieces {
    /// The text of `bytes` after what was carried, less a character cut at its end.
    pub(crate) fn push(&mut self, bytes: &[u8]) -> String {
        self.carry.extend_from_slice(bytes);
        let keep = incomplete_tail(&self.carry);
        let whole = self.carry.len() - keep;
        let text = String::from_utf8_lossy(&self.carry[..whole]).into_owned();
        self.carry.drain(..whole);
        text
    }

    /// What is left at the end of the pipe: a cut character, as U+FFFD.
    pub(crate) fn finish(&mut self) -> String {
        let text = String::from_utf8_lossy(&self.carry).into_owned();
        self.carry.clear();
        text
    }
}

/// How many bytes at the end of `bytes` start a character that is not complete yet (0 to 3).
fn incomplete_tail(bytes: &[u8]) -> usize {
    for back in 1..=bytes.len().min(3) {
        let b = bytes[bytes.len() - back];
        if b & 0b1100_0000 == 0b1000_0000 {
            continue; // a continuation byte: look further back for its lead
        }
        let needed = match b {
            0xC0..=0xDF => 2,
            0xE0..=0xEF => 3,
            0xF0..=0xF7 => 4,
            _ => return 0,
        };
        return if needed > back { back } else { 0 };
    }
    0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_character_cut_between_reads_is_rejoined() {
        let mut d = Utf8Pieces::default();
        let euro = "€".as_bytes(); // three bytes
        assert_eq!(d.push(&[b'a', euro[0]]), "a");
        assert_eq!(d.push(&euro[1..2]), "");
        assert_eq!(d.push(&[euro[2], b'b']), "€b");
        assert_eq!(d.finish(), "");
    }

    #[test]
    fn invalid_bytes_are_replaced_and_a_cut_end_is_said() {
        let mut d = Utf8Pieces::default();
        assert_eq!(d.push(&[b'x', 0xFF, b'y']), "x\u{FFFD}y");
        assert_eq!(d.push(&[0xE2, 0x82]), "");
        assert_eq!(d.finish(), "\u{FFFD}");
    }
}
