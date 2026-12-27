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
