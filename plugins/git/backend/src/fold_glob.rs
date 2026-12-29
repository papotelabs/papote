//! The matcher of the setting `reviewFold` (wiki: Git plugin › Review): which files of a review are
//! shown folded. A small glob, written here so no pattern a person types can run long: matching is
//! a table over (pattern segments × path segments), and a segment against a pattern segment is
//! bounded by their lengths. No regular expression is built.
//!
//! **Syntax** (one pattern per setting line; blank lines and lines starting with `#` are ignored):
//! - The path is the repository-relative one, `/`-separated, and a pattern matches all of it.
//! - `*` matches any run of characters inside one folder or file name, `?` one character.
//! - A segment that is only `**` matches any number of folders, none included: `**/Cargo.lock`
//!   matches `Cargo.lock` and `a/b/Cargo.lock`. A trailing `**` needs at least one more name:
//!   `dist/**` matches `dist/a.js` and `dist/x/y.js`, not `dist` itself. `**` inside a name is `*`.
//! - A trailing `/` names a folder and everything in it: `dist/` is `dist/**`.
//! - A leading `/` is dropped (a pattern is always anchored). A leading `!` keeps the file
//!   unfolded; the **last** pattern that matches decides, as in a `.gitignore`.
//! - Case counts. `[...]` and `\` are plain characters.

/// The settings' own defaults (`plugin.json`; a test keeps the two equal).
pub const DEFAULT_PATTERNS: [&str; 6] = ["**/pnpm-lock.yaml", "**/package-lock.json", "**/Cargo.lock", "**/*.min.js", "**/*.gen.ts", "**/dist/**"];
/// The most patterns read, and the longest one, in bytes: the rest is dropped.
pub const MAX_PATTERNS: usize = 256;
pub const MAX_PATTERN: usize = 512;
/// The longest path, in bytes, that is matched at all.
const MAX_PATH: usize = 4096;

#[derive(Debug, Clone, PartialEq, Eq)]
enum Segment {
    /// `**` alone: any number of folders, none included.
    Folders,
    /// A name with `*` and `?`.
    Name(Vec<char>),
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct Rule {
    keep: bool,
    /// The pattern as written (without its `!`), what a row says it was folded by.
    text: String,
    segments: Vec<Segment>,
}

/// The patterns of a `reviewFold` setting, compiled.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct FoldRules {
    rules: Vec<Rule>,
}

fn compile(line: &str) -> Option<Rule> {
    let line = line.trim();
    if line.is_empty() || line.starts_with('#') || line.len() > MAX_PATTERN {
        return None;
    }
    let (keep, body) = match line.strip_prefix('!') {
        Some(rest) => (true, rest.trim_start()),
        None => (false, line),
    };
    let folder = body.ends_with('/');
    let anchored = body.trim_start_matches('/');
    let mut segments: Vec<Segment> = anchored
        .split('/')
        .filter(|s| !s.is_empty())
        .map(|s| if s == "**" { Segment::Folders } else { Segment::Name(s.replace("**", "*").chars().collect()) })
        .collect();
    if segments.is_empty() {
        return None;
    }
    if folder {
        segments.push(Segment::Folders);
    }
    // A trailing `**` stands for what is inside: at least one name.
    if segments.len() > 1 && segments.last() == Some(&Segment::Folders) {
        segments.push(Segment::Name(vec!['*']));
    }
    Some(Rule { keep, text: body.to_owned(), segments })
}

/// `*` and `?` against one name, linearly bounded: the last `*` is the only one that backtracks.
fn name_matches(pattern: &[char], name: &[char]) -> bool {
    let (mut p, mut n) = (0, 0);
    let mut star: Option<(usize, usize)> = None;
    while n < name.len() {
        match pattern.get(p) {
            Some('*') => {
                star = Some((p, n));
                p += 1;
            }
            Some(c) if *c == '?' || *c == name[n] => {
                p += 1;
                n += 1;
            }
            _ => match star {
                Some((sp, sn)) => {
                    p = sp + 1;
                    n = sn + 1;
                    star = Some((sp, sn + 1));
                }
                None => return false,
            },
        }
    }
    pattern[p..].iter().all(|c| *c == '*')
}

impl Rule {
    fn matches(&self, path: &[Vec<char>]) -> bool {
        // `ahead[j]`: the segments after this one match the path from its segment j.
        let mut ahead = vec![false; path.len() + 1];
        ahead[path.len()] = true;
        for segment in self.segments.iter().rev() {
            let mut here = vec![false; path.len() + 1];
            for j in (0..=path.len()).rev() {
                here[j] = match segment {
                    Segment::Folders => ahead[j] || (j < path.len() && here[j + 1]),
                    Segment::Name(name) => j < path.len() && ahead[j + 1] && name_matches(name, &path[j]),
                };
            }
            ahead = here;
        }
        ahead[0]
    }
}

impl FoldRules {
    /// Compiles setting lines; blank lines, comments and lines too long are dropped, and at most
    /// [`MAX_PATTERNS`] patterns are kept.
    pub fn parse<'a>(lines: impl IntoIterator<Item = &'a str>) -> Self {
        Self { rules: lines.into_iter().filter_map(compile).take(MAX_PATTERNS).collect() }
    }

    /// The pattern that folds `path`, as written: the last one that matches, unless it starts with
    /// `!`. None when the path is not folded (or is empty, has an empty name, or is too long).
    pub fn folding(&self, path: &str) -> Option<&str> {
        if path.is_empty() || path.len() > MAX_PATH || path.split('/').any(str::is_empty) {
            return None;
        }
        let segments: Vec<Vec<char>> = path.split('/').map(|s| s.chars().collect()).collect();
        let last = self.rules.iter().rfind(|rule| rule.matches(&segments))?;
        (!last.keep).then_some(last.text.as_str())
    }
}
