//! The changes that turn one text into another, by lines, as the editor counts offsets (wiki:
//! Code editor widget › The document, "A change is `{ from, to, insert }` against the text of
//! `base`"). Used by `editor.changes` (what the disk changed since the editor's base) and by an
//! agent's edit held as a proposal (decision 13).
//!
//! Myers' O(ND) diff on whole lines, after the common head and tail are cut off; a line keeps
//! its `\n`, so a change of the last line's ending is a change of that line. The widget judges
//! overlap on lines, so a line-level diff is what it needs: two edits far apart stay two changes.
//! Past [`MAX_EDITS`] lines added or removed the diff gives up (`None`), and the caller answers
//! `reload: true` instead.

use crate::save::Change;

/// Lines added plus lines removed past which the diff stops: its memory grows as their square.
pub const MAX_EDITS: usize = 2000;

/// The text cut into lines, each with its `\n` (the last may have none).
fn lines(text: &str) -> Vec<&str> {
    text.split_inclusive('\n').collect()
}

/// The changes that turn `a` into `b`: offsets in UTF-16 units into `a`, sorted, not
/// overlapping, each a run of whole lines. `None` when they are too many to find quickly.
pub fn changes(a: &str, b: &str) -> Option<Vec<Change>> {
    let la = lines(a);
    let lb = lines(b);
    let head = la.iter().zip(&lb).take_while(|(x, y)| x == y).count();
    let tail = la[head..].iter().rev().zip(lb[head..].iter().rev()).take_while(|(x, y)| x == y).count();
    let (ma, mb) = (&la[head..la.len() - tail], &lb[head..lb.len() - tail]);
    let hunks = myers(ma, mb)?;
    // Where each line of `a` starts, in UTF-16 units.
    let mut starts = Vec::with_capacity(la.len() + 1);
    let mut at = 0;
    for l in &la {
        starts.push(at);
        at += l.encode_utf16().count();
    }
    starts.push(at);
    Some(
        hunks
            .into_iter()
            .map(|(a0, a1, b0, b1)| Change {
                from: starts[head + a0],
                to: starts[head + a1],
                insert: mb[b0..b1].concat(),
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
/// that does not fit `a` is kept as it is.
pub fn tighten(a: &str, changes: Vec<Change>) -> Vec<Change> {
    let units = |s: &str| s.encode_utf16().count();
    let mut seen = (0, 0);
    let mut out = Vec::with_capacity(changes.len());
    for c in changes {
        let (Some(from), Some(to)) = (byte_of(a, seen, c.from), byte_of(a, seen, c.to)) else {
            out.push(c);
            continue;
        };
        if to < from {
            out.push(c);
            continue;
        }
        seen = (from, c.from);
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

/// A run of lines `a[a0..a1]` replaced by `b[b0..b1]`.
type Hunk = (usize, usize, usize, usize);

/// Myers' greedy diff, kept per round for the walk back; the runs of edits as hunks.
fn myers(a: &[&str], b: &[&str]) -> Option<Vec<Hunk>> {
    if a.is_empty() && b.is_empty() {
        return Some(Vec::new());
    }
    let (trace, rounds) = forward(a, b)?;
    let edits = walk_back(&trace, rounds, a.len() as isize, b.len() as isize);
    Some(hunks_of(&edits, a.len(), b.len()))
}

/// The furthest x reached on diagonal `k` in round `d`, before following the diagonal: from the
/// one above (an added line) or the one before (a removed line), whichever reached further.
fn furthest(v: &[isize], i: usize, k: isize, d: isize) -> isize {
    if k == -d || (k != d && v[i - 1] < v[i + 1]) { v[i + 1] } else { v[i - 1] + 1 }
}

/// The rounds of the greedy search up to the one that reaches the end of both texts: `trace[d]` is
/// `v` before round `d`, over k in -(d+1)..=d+1. `None` past [`MAX_EDITS`].
fn forward(a: &[&str], b: &[&str]) -> Option<(Vec<Vec<isize>>, isize)> {
    let (n, m) = (a.len() as isize, b.len() as isize);
    let limit = ((n + m) as usize).min(MAX_EDITS) as isize;
    let off = limit + 1;
    let mut v = vec![0isize; (2 * limit + 3) as usize];
    let mut trace: Vec<Vec<isize>> = Vec::new();
    for d in 0..=limit {
        trace.push(v[(off - d - 1) as usize..=(off + d + 1) as usize].to_vec());
        for k in (-d..=d).step_by(2) {
            let i = (off + k) as usize;
            let mut x = furthest(&v, i, k, d);
            let mut y = x - k;
            while x < n && y < m && a[x as usize] == b[y as usize] {
                x += 1;
                y += 1;
            }
            v[i] = x;
            if x >= n && y >= m {
                return Some((trace, d));
            }
        }
    }
    None
}

/// The single-line edits of the shortest path, from the end back to the start, as
/// (removed?, index in `a` or `b`), in order.
fn walk_back(trace: &[Vec<isize>], rounds: isize, n: isize, m: isize) -> Vec<(bool, usize)> {
    let mut edits: Vec<(bool, usize)> = Vec::new();
    let (mut x, mut y) = (n, m);
    for d in (1..=rounds).rev() {
        let prev = &trace[d as usize];
        let at = |k: isize| prev[(k + d + 1) as usize];
        let k = x - y;
        let down = k == -d || (k != d && at(k - 1) < at(k + 1));
        let pk = if down { k + 1 } else { k - 1 };
        let px = at(pk);
        let py = px - pk;
        // The diagonal of round `d`, back to just after its one edit.
        while x > px && y > py {
            x -= 1;
            y -= 1;
        }
        edits.push(if down { (false, py as usize) } else { (true, px as usize) });
        x = px;
        y = py;
    }
    edits.reverse();
    edits
}

/// Groups the single-line edits into runs: lines of `a` removed and of `b` added between two
/// lines kept by both.
fn hunks_of(edits: &[(bool, usize)], n: usize, m: usize) -> Vec<Hunk> {
    let mut out: Vec<Hunk> = Vec::new();
    // Walk both texts: an edit at (ia, ib) follows the kept lines before it.
    let (mut ia, mut ib) = (0usize, 0usize);
    let mut current: Option<Hunk> = None;
    for &(removed, at) in edits {
        // Lines kept by both up to this edit.
        let kept = if removed { at - ia } else { at - ib };
        if kept > 0 {
            if let Some(h) = current.take() {
                out.push(h);
            }
            ia += kept;
            ib += kept;
        }
        let h = current.get_or_insert((ia, ia, ib, ib));
        if removed {
            ia += 1;
            h.1 = ia;
        } else {
            ib += 1;
            h.3 = ib;
        }
    }
    if let Some(h) = current {
        out.push(h);
    }
    debug_assert!(ia <= n && ib <= m);
    out
}
