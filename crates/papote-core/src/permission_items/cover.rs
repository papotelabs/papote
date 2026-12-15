//! Matching (wiki: Permissions and approval levels › 1 and 3): whether an item covers an act, or
//! another item, and how precise an item is.
//!
//! One function does both, so the list a plugin holds, the rules of a level and the "Never
//! used" warning agree: `a.covers(b)` is true when everything `b` can match, `a` matches too.
//! Where `b` is a glob the answer is conservative: `*` of `b` is only matched by a `*` of `a`.
//!
//! Path variables are not resolved: `${workspace}/**` does not cover an absolute path that
//! happens to lie in the workspace. Acts are built from the variable form.

use super::item::{Item, Kind};
use super::target::{file_segments, parse_origin};

/// How precise an item is, to order the items of a plain list that cover one act. Compared
/// field by field: a value beats a glob; for files the deeper folder wins; then more literal
/// characters win.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct Precision {
    /// The item is a value, not a glob.
    pub is_value: bool,
    /// For a file item (or a grant of one), the folders named, `**` not counted; 0 otherwise.
    pub depth: usize,
    /// The characters that are not `*`.
    pub literal: usize,
}

impl Item {
    /// Whether this item covers `other` (an act, or another item): same kind and every thing
    /// `other` names lies within what this one names. A file item on a folder covers what lies
    /// inside it.
    pub fn covers(&self, other: &Item) -> bool {
        if self.kind() != other.kind() {
            return false;
        }
        match self.kind() {
            k if k.is_files() => files_cover(self.target(), other.target()),
            Kind::Network | Kind::Page | Kind::Embed => origin_cover(self.target(), other.target()),
            Kind::PluginGrant => match (self.wrapped(), other.wrapped()) {
                (Some(a), Some(b)) => {
                    text_covers(&a.plugin, &b.plugin)
                        && match (&a.inner, &b.inner) {
                            (None, _) => true,
                            (Some(_), None) => false,
                            (Some(x), Some(y)) => x.covers(y),
                        }
                }
                _ => false,
            },
            _ => text_covers(self.target(), other.target()),
        }
    }

    /// Whether some act could be matched by both items, neither covering the other needed.
    /// Sound one way only: never `false` when an act is matched by both, and `true` where it
    /// cannot tell (folder paths), so a caller warns rather than misses.
    pub fn may_overlap(&self, other: &Item) -> bool {
        if self.kind() != other.kind() {
            return false;
        }
        if self.covers(other) || other.covers(self) {
            return true;
        }
        match self.kind() {
            k if k.is_files() => true,
            Kind::Network | Kind::Page | Kind::Embed => origins_meet(self.target(), other.target()),
            Kind::PluginGrant => match (self.wrapped(), other.wrapped()) {
                (Some(a), Some(b)) => {
                    globs_meet(&a.plugin, &b.plugin)
                        && match (&a.inner, &b.inner) {
                            (Some(x), Some(y)) => x.may_overlap(y),
                            _ => true,
                        }
                }
                _ => true,
            },
            _ => globs_meet(self.target(), other.target()),
        }
    }

    /// How precise the item is; see [`Precision`].
    pub fn precision(&self) -> Precision {
        Precision {
            is_value: !self.is_glob(),
            depth: self.depth(),
            literal: self.target().chars().filter(|c| *c != '*').count(),
        }
    }

    fn depth(&self) -> usize {
        if self.kind().is_files() {
            return file_segments(self.target())
                .iter()
                .filter(|s| **s != "**")
                .count();
        }
        self.wrapped()
            .and_then(|w| w.inner.as_deref())
            .map_or(0, Item::depth)
    }
}

/// Whether the glob `pattern` covers `text` entirely; a `*` of `text` is matched only by a `*`
/// of `pattern`, so a glob can be compared with a glob. Linear passes, no backtracking blow-up.
pub(crate) fn text_covers(pattern: &str, text: &str) -> bool {
    let tokens = |s: &str| -> Vec<Option<char>> {
        s.chars()
            .map(|c| if c == '*' { None } else { Some(c) })
            .collect()
    };
    let (p, t) = (tokens(pattern), tokens(text));
    let (mut i, mut j) = (0, 0);
    let mut star: Option<(usize, usize)> = None;
    while j < t.len() {
        if i < p.len() && p[i].is_some() && p[i] == t[j] {
            i += 1;
            j += 1;
        } else if i < p.len() && p[i].is_none() {
            star = Some((i, j));
            i += 1;
        } else if let Some((si, sj)) = star {
            i = si + 1;
            j = sj + 1;
            star = Some((si, sj + 1));
        } else {
            return false;
        }
    }
    p[i..].iter().all(Option::is_none)
}

/// Whether some text is matched by both globs (`*` any run of characters, empty included): a
/// walk over the pairs of positions, each visited once.
pub(crate) fn globs_meet(a: &str, b: &str) -> bool {
    let (a, b): (Vec<char>, Vec<char>) = (a.chars().collect(), b.chars().collect());
    let (n, m) = (a.len(), b.len());
    let mut seen = vec![vec![false; m + 1]; n + 1];
    let mut todo = vec![(0, 0)];
    while let Some((i, j)) = todo.pop() {
        if seen[i][j] {
            continue;
        }
        seen[i][j] = true;
        if (i, j) == (n, m) {
            return true;
        }
        let star_a = i < n && a[i] == '*';
        let star_b = j < m && b[j] == '*';
        // A star may end, matching no more.
        if star_a {
            todo.push((i + 1, j));
        }
        if star_b {
            todo.push((i, j + 1));
        }
        // One character read by both: two equal letters, or a star taking the other's letter.
        if i < n && j < m {
            match (star_a, star_b) {
                (false, false) if a[i] == b[j] => todo.push((i + 1, j + 1)),
                (true, false) => todo.push((i, j + 1)),
                (false, true) => todo.push((i + 1, j)),
                _ => {}
            }
        }
    }
    false
}

/// Whether some origin is matched by both origin globs; `true` when one does not read.
fn origins_meet(a: &str, b: &str) -> bool {
    if a == "*" || b == "*" {
        return true;
    }
    let (Ok(p), Ok(o)) = (parse_origin(a), parse_origin(b)) else {
        return true;
    };
    p.scheme == o.scheme
        && globs_meet(&p.host, &o.host)
        && globs_meet(&p.effective_port(), &o.effective_port())
}

/// Folder by folder: `**` takes any number of folders, `*` any run within one; once the pattern
/// is used up, what is left of `other` lies inside the folder and is covered.
fn files_cover(pattern: &str, other: &str) -> bool {
    let p = file_segments(pattern);
    let o = file_segments(other);
    let (n, m) = (p.len(), o.len());
    let mut cov = vec![vec![false; m + 1]; n + 1];
    cov[n].iter_mut().for_each(|c| *c = true);
    for i in (0..n).rev() {
        for j in (0..=m).rev() {
            cov[i][j] = if p[i] == "**" {
                cov[i + 1][j] || (j < m && cov[i][j + 1])
            } else {
                j < m && o[j] != "**" && text_covers(p[i], o[j]) && cov[i + 1][j + 1]
            };
        }
    }
    cov[0][0]
}

/// The host globs of the `blocked` network items that win over the granted network item
/// `granted` for some host it covers: as precise or more (Blocked wins a tie), of its scheme,
/// with a port pattern that covers its port. What reads only Granted entries (the runner, the
/// proxy) refuses a host one of them names, and so answers as [`super::Permissions::decide`]
/// does. `None` when `granted` is no network origin.
pub fn network_exceptions(granted: &Item, blocked: &[Item]) -> Option<Vec<String>> {
    if granted.kind() != Kind::Network {
        return None;
    }
    let origin = parse_origin(granted.target()).ok()?;
    let port = origin.effective_port();
    let precision = granted.precision();
    let hosts = blocked
        .iter()
        .filter(|b| b.kind() == Kind::Network && b.precision() >= precision)
        .filter_map(|b| {
            if b.target() == "*" {
                return Some("*".to_owned());
            }
            let o = parse_origin(b.target()).ok()?;
            (o.scheme == origin.scheme && text_covers(&o.effective_port(), &port)).then_some(o.host)
        })
        .collect();
    Some(hosts)
}

/// Whether the host glob `pattern` (`*` any run of characters), one of
/// [`network_exceptions`], names `host`.
pub fn host_glob_covers(pattern: &str, host: &str) -> bool {
    text_covers(pattern, host)
}

fn origin_cover(pattern: &str, other: &str) -> bool {
    if pattern == "*" {
        return true;
    }
    if other == "*" {
        return false;
    }
    let (Ok(p), Ok(o)) = (parse_origin(pattern), parse_origin(other)) else {
        return false;
    };
    p.scheme == o.scheme
        && text_covers(&p.host, &o.host)
        && text_covers(&p.effective_port(), &o.effective_port())
}
