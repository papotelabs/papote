//! The changes that turn one text into another, by lines, as the editor counts offsets (wiki:
//! Code editor widget › The document, "A change is `{ from, to, insert }` against the text of
//! `base`"). Used by `editor.changes` (what the disk changed since the editor's base) and by an
//! agent's edit held as a proposal (decision 13).
//!
//! Myers' O(ND) diff on whole lines (`papote_plugin_support::linediff`), after the common head and
//! tail are cut off; a line keeps its `\n`, so a change of the last line's ending is a change of
//! that line. The widget judges overlap on lines, so a line-level diff is what it needs: two edits
//! far apart stay two changes. Past [`MAX_EDITS`] lines added or removed the diff gives up
//! (`None`), and the caller answers `reload: true` instead.

use papote_plugin_support::linediff::{hunks, lines};

use crate::save::Change;

/// Lines added plus lines removed past which the diff stops: its memory grows as their square.
pub const MAX_EDITS: usize = 2000;

/// The changes that turn `a` into `b`: offsets in UTF-16 units into `a`, sorted, not
/// overlapping, each a run of whole lines. `None` when they are too many to find quickly.
pub fn changes(a: &str, b: &str) -> Option<Vec<Change>> {
    let found = hunks(a, b, MAX_EDITS)?;
    let la = lines(a);
    let lb = lines(b);
    // Where each line of `a` starts, in UTF-16 units.
    let mut starts = Vec::with_capacity(la.len() + 1);
    let mut at = 0;
    for l in &la {
        starts.push(at);
        at += l.encode_utf16().count();
    }
    starts.push(at);
    Some(
        found
            .into_iter()
            .map(|(a0, a1, b0, b1)| Change {
                from: starts[a0],
                to: starts[a1],
                insert: lb[b0..b1].concat(),
            })
            .collect(),
    )
}

/// The byte offset in `text` of its UTF-16 offset `unit`, walking on from a byte offset and its
/// UTF-16 offset (`at`); `None` when `unit` is inside a character or past the end.
fn byte_of(text: &str, at: (usize, usize), unit: usize) -> Option<usize> {
    let (mut byte, mut units) = at;
    for c in text.get(byte..)?.chars() {
        if units >= unit {
            break;
        }
        units += c.len_utf16();
        byte += c.len_utf8();
    }
    (units == unit).then_some(byte)
}

/// Each change of `changes` (against `a`, sorted) cut down to what differs: the characters its
/// replaced text and its insert share at their start and at their end are left out, and a change
/// that then changes nothing is dropped. For a save's `transform`, which goes into a buffer the
/// person may be typing in: a cursor in a line the save chain rewrote stays by its text rather
/// than go to the start of the line, and what was typed meanwhile stays in its line. A change
/// that does not fit `a` is kept as it is. One walk of `a` up to the last change, and of each
/// change's own text: nothing grows with the file but that walk.
pub fn tighten(a: &str, changes: Vec<Change>) -> Vec<Change> {
    let units = |s: &str| s.encode_utf16().count();
    let mut seen = (0, 0);
    let mut out = Vec::with_capacity(changes.len());
    for c in changes {
        let Some(from) = byte_of(a, seen, c.from) else {
            out.push(c);
            continue;
        };
        // From `from` on, not from the last change again: the text is walked once in all.
        let Some(to) = (c.to >= c.from).then(|| byte_of(a, (from, c.from), c.to)).flatten() else {
            out.push(c);
            continue;
        };
        seen = (to, c.to);
        let old = &a[from..to];
        let same = |(x, y): &(char, char)| x == y;
        let head: usize = old.chars().zip(c.insert.chars()).take_while(same).map(|(x, _)| x.len_utf8()).sum();
        let (old, new) = (&old[head..], &c.insert[head..]);
        let tail: usize = old.chars().rev().zip(new.chars().rev()).take_while(same).map(|(x, _)| x.len_utf8()).sum();
        let (old, new) = (&old[..old.len() - tail], &new[..new.len() - tail]);
        if old.is_empty() && new.is_empty() {
            continue;
        }
        let at = c.from + units(&a[from..from + head]);
        out.push(Change {
            from: at,
            to: at + units(old),
            insert: new.to_owned(),
        });
    }
    out
}
