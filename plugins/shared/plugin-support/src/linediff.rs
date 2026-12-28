//! The hunks that turn one text into another, by lines: Myers' O(ND) diff on whole lines, after the
//! common head and tail are cut off. A line keeps its `\n`, so a change of the last line's ending
//! is a change of that line. The diff gives up (`None`) past a number of lines added plus removed
//! that the caller sets, as its memory grows as their square.
//!
//! One file for the Files plugin (`textdiff.rs`) and the Git plugin (`linechanges.rs`), each of
//! which sets its own limit.

/// A run of lines `old[a0..a1]` replaced by `new[b0..b1]` (0-based, end excluded), as
/// `(a0, a1, b0, b1)`.
pub type Hunk = (usize, usize, usize, usize);

/// The text cut into lines, each with its `\n` (the last may have none).
pub fn lines(text: &str) -> Vec<&str> {
    text.split_inclusive('\n').collect()
}

/// The hunks that turn `old` into `new`, by lines, as indices into the lines of each; `None` when
/// more than `max_edits` lines are added plus removed.
pub fn hunks(old: &str, new: &str, max_edits: usize) -> Option<Vec<Hunk>> {
    let (la, lb) = (lines(old), lines(new));
    let head = la.iter().zip(&lb).take_while(|(x, y)| x == y).count();
    let tail = la[head..].iter().rev().zip(lb[head..].iter().rev()).take_while(|(x, y)| x == y).count();
    let (ma, mb) = (&la[head..la.len() - tail], &lb[head..lb.len() - tail]);
    let found = myers(ma, mb, max_edits)?;
    Some(found.into_iter().map(|(a0, a1, b0, b1)| (head + a0, head + a1, head + b0, head + b1)).collect())
}

/// Myers' greedy diff, kept per round for the walk back; the runs of edits as hunks.
fn myers(a: &[&str], b: &[&str], max_edits: usize) -> Option<Vec<Hunk>> {
    if a.is_empty() && b.is_empty() {
        return Some(Vec::new());
    }
    let (trace, rounds) = forward(a, b, max_edits)?;
    let edits = walk_back(&trace, rounds, a.len() as isize, b.len() as isize);
    Some(hunks_of(&edits, a.len(), b.len()))
}

/// The furthest x reached on diagonal `k` in round `d`, before following the diagonal: from the
/// one above (an added line) or the one before (a removed line), whichever reached further.
fn furthest(v: &[isize], i: usize, k: isize, d: isize) -> isize {
    if k == -d || (k != d && v[i - 1] < v[i + 1]) { v[i + 1] } else { v[i - 1] + 1 }
}

/// The rounds of the greedy search up to the one that reaches the end of both texts: `trace[d]` is
/// `v` before round `d`, over k in -(d+1)..=d+1. `None` past `max_edits`.
fn forward(a: &[&str], b: &[&str], max_edits: usize) -> Option<(Vec<Vec<isize>>, isize)> {
    let (n, m) = (a.len() as isize, b.len() as isize);
    let limit = ((n + m) as usize).min(max_edits) as isize;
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

#[cfg(test)]
mod tests;
