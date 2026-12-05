//! Globs, and the skip rules of Files' own search: the `exclude` setting and `.gitignore`
//! (decision 12).
//!
//! A small reading of gitignore: `#` comments, a trailing `/` for folders only, a pattern with
//! a `/` anchored to its file's folder, `*`, `**`, `?` and `[…]`. Not read: negations (`!`,
//! skipped), the global gitignore and `.git/info/exclude`. `rg`, when installed, reads them
//! all, so its answers can skip a few more files than Files' own search.

/// A glob over a `/` path: `*` and `?` stay within a segment, `**` crosses them.
pub fn glob_match(pat: &str, text: &str) -> bool {
    let p: Vec<char> = pat.chars().collect();
    let t: Vec<char> = text.chars().collect();
    matches(&p, &t, &mut Failed::new(&p, &t))
}

/// The (rest of the pattern, rest of the text) pairs known not to match. A pattern of several
/// stars (`*a*a*a*a*b`, from a `.gitignore` of any repository) would try every way to split the
/// text among them: remembering the failures keeps it to one try for each pair.
struct Failed {
    seen: Vec<bool>,
    width: usize,
}

impl Failed {
    /// A pattern with at most one star tries each position once: nothing is kept for it.
    fn new(p: &[char], t: &[char]) -> Self {
        let stars = p.iter().filter(|&&c| c == '*').count();
        let width = t.len() + 1;
        let seen = if stars > 1 { vec![false; (p.len() + 1) * width] } else { Vec::new() };
        Self { seen, width }
    }

    fn at(&self, p: &[char], t: &[char]) -> usize {
        p.len() * self.width + t.len()
    }
}

fn matches(p: &[char], t: &[char], failed: &mut Failed) -> bool {
    let at = failed.at(p, t);
    if failed.seen.get(at) == Some(&true) {
        return false;
    }
    let hit = matches_here(p, t, failed);
    if !hit && let Some(seen) = failed.seen.get_mut(at) {
        *seen = true;
    }
    hit
}

fn matches_here(p: &[char], t: &[char], failed: &mut Failed) -> bool {
    match p.first() {
        None => t.is_empty(),
        Some('*') if p.get(1) == Some(&'*') => matches_any_depth(&p[2..], t, failed),
        Some('*') => matches_in_segment(&p[1..], t, failed),
        Some('?') => t.first().is_some_and(|&c| c != '/') && matches(&p[1..], &t[1..], failed),
        Some('[') => matches_class(p, t, failed),
        Some(&c) => t.first() == Some(&c) && matches(&p[1..], &t[1..], failed),
    }
}

/// `**` then `rest`: any text at all, `/` included.
fn matches_any_depth(rest: &[char], t: &[char], failed: &mut Failed) -> bool {
    // `**/` also matches no folder at all.
    if rest.first() == Some(&'/') && matches(&rest[1..], t, failed) {
        return true;
    }
    (0..=t.len()).any(|i| matches(rest, &t[i..], failed))
}

/// `*` then `rest`: any text within one segment.
fn matches_in_segment(rest: &[char], t: &[char], failed: &mut Failed) -> bool {
    for i in 0..=t.len() {
        if matches(rest, &t[i..], failed) {
            return true;
        }
        if t.get(i) == Some(&'/') {
            break;
        }
    }
    false
}

/// Whether `c` is in a class's members: single characters and `a-z` ranges.
fn in_class(class: &[char], c: char) -> bool {
    let mut hit = false;
    let mut i = 0;
    while i < class.len() {
        if i + 2 < class.len() && class[i + 1] == '-' {
            hit |= class[i] <= c && c <= class[i + 2];
            i += 3;
        } else {
            hit |= class[i] == c;
            i += 1;
        }
    }
    hit
}

/// `[…]` at the start of `p`: one character of the class (or not of it after `!` or `^`); a `[`
/// with no closing `]`, or an empty class, is an ordinary character.
fn matches_class(p: &[char], t: &[char], failed: &mut Failed) -> bool {
    let Some(end) = p.iter().position(|&c| c == ']').filter(|&end| end > 1) else {
        return t.first() == Some(&'[') && matches(&p[1..], &t[1..], failed);
    };
    let class = &p[1..end];
    let (neg, class) = match class.first() {
        Some('!') | Some('^') => (true, &class[1..]),
        _ => (false, class),
    };
    let Some(&c) = t.first() else { return false };
    in_class(class, c) != neg && c != '/' && matches(&p[end + 1..], &t[1..], failed)
}

/// A search's glob over a path relative to the workspace, read as rg reads `--glob` (and
/// gitignore a line): one without a `/` matches the file's name at any depth (`*.rs` finds
/// `src/main.rs`), one with a `/` matches the whole path.
pub fn path_glob_match(pat: &str, path: &str) -> bool {
    if pat.contains('/') {
        glob_match(pat, path)
    } else {
        glob_match(pat, path.rsplit('/').next().unwrap_or(path))
    }
}

/// Whether a path names a glob rather than a file or folder.
pub fn is_glob(path: &str) -> bool {
    path.contains(['*', '?', '['])
}

/// One line of `exclude` or of a `.gitignore`.
#[derive(Debug, Clone)]
pub struct Rule {
    pat: String,
    dir_only: bool,
    anchored: bool,
}

impl Rule {
    pub fn parse(line: &str) -> Option<Rule> {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') || line.starts_with('!') {
            return None;
        }
        let dir_only = line.ends_with('/');
        let body = line.trim_end_matches('/');
        let anchored = body.contains('/');
        let pat = body.trim_start_matches('/').to_owned();
        (!pat.is_empty()).then_some(Rule { pat, dir_only, anchored })
    }

    /// `rel` is relative to the rule's own folder.
    pub fn hits(&self, rel: &str, is_dir: bool) -> bool {
        if self.dir_only && !is_dir {
            return false;
        }
        if self.anchored {
            glob_match(&self.pat, rel)
        } else {
            glob_match(&self.pat, rel.rsplit('/').next().unwrap_or(rel))
        }
    }
}

/// The rules of a `.gitignore` text.
pub fn parse_all(text: &str) -> Vec<Rule> {
    text.lines().filter_map(Rule::parse).collect()
}

/// The `.gitignore` files in force at one place of a walk, each with the folder it sits in
/// (empty for the workspace's own). Rules of a deeper file apply to paths under its folder.
#[derive(Default)]
pub struct Gitignores {
    stack: Vec<(String, Vec<Rule>)>,
}

impl Gitignores {
    /// Reads `<base>/.gitignore` under `root`, when there is one.
    pub fn load(&mut self, root: &std::path::Path, base: &str) {
        let file = if base.is_empty() {
            root.join(".gitignore")
        } else {
            root.join(base).join(".gitignore")
        };
        if let Ok(text) = std::fs::read_to_string(file) {
            self.stack.push((base.to_owned(), parse_all(&text)));
        }
    }

    /// How many files are loaded: give it back to [`Gitignores::truncate`] when leaving a folder.
    pub fn depth(&self) -> usize {
        self.stack.len()
    }

    pub fn truncate(&mut self, depth: usize) {
        self.stack.truncate(depth);
    }

    /// Whether `rel` (relative to the workspace) is ignored by one of the loaded files.
    pub fn ignores(&self, rel: &str, is_dir: bool) -> bool {
        self.stack.iter().any(|(base, rules)| {
            let r = if base.is_empty() {
                Some(rel)
            } else {
                rel.strip_prefix(base.as_str()).and_then(|r| r.strip_prefix('/'))
            };
            r.is_some_and(|r| rules.iter().any(|rule| rule.hits(r, is_dir)))
        })
    }
}
