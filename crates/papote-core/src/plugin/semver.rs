//! Semver of plugins: the `version` check and the ranges `requires` names
//! (`">=1.2.0 <2.0.0"`), so the store page can say whether a required plugin's version fits.
//!
//! A subset of npm's ranges, enough for what a manifest writes: comparators `>=`, `>`, `<=`,
//! `<`, `=`, a bare version, `^`, `~`, joined by spaces (all must hold) and `||` (any side). An
//! operator may stand apart from its version (`>= 1.2.0`). A version may be partial, its open
//! parts left out or written `x`, `X` or `*` (`1.2`, `1.x`, `*`), and reads as npm reads it:
//! `>1.2` is `>=1.3.0`, `<=1.2` is `<1.3.0`, `1.2` and `=1.2` are `>=1.2.0 <1.3.0`. A range
//! outside it (a hyphen range `1.0.0 - 2.0.0`, `~>`) is "not understood" ([`satisfies`] gives
//! `None`), never an error: `requires` is kept as written.
//!
//! One departure from npm: a pre-release is held against a range by precedence alone
//! (`1.3.0-beta.1` satisfies `>=1.2.0`), where npm leaves it out unless a comparator of the
//! same `major.minor.patch` names a pre-release.

use std::cmp::Ordering;

/// A parsed `major.minor.patch[-pre][+build]`; build metadata is ignored, as semver says.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Version {
    major: u64,
    minor: u64,
    patch: u64,
    pre: Option<String>,
}

impl Version {
    /// Reads a full version (`1.2.3`, `1.2.3-beta.1`); `None` otherwise.
    pub fn parse(text: &str) -> Option<Self> {
        let (v, n) = Self::partial(text)?;
        (n == 3).then_some(v)
    }

    /// Reads `1`, `1.2` or `1.2.3[-pre]`, filling the missing parts with 0; also returns how
    /// many parts were written.
    fn partial(text: &str) -> Option<(Self, usize)> {
        let text = match text.split_once('+') {
            Some((rest, build)) if build_identifiers_ok(build) => rest,
            Some(_) => return None,
            None => text,
        };
        let (core, pre) = match text.split_once('-') {
            Some((c, p)) if pre_identifiers_ok(p) => (c, Some(p.to_owned())),
            Some(_) => return None,
            None => (text, None),
        };
        let mut nums = [0u64; 3];
        let parts: Vec<&str> = core.split('.').collect();
        if parts.is_empty() || parts.len() > 3 {
            return None;
        }
        for (slot, part) in nums.iter_mut().zip(&parts) {
            if part.is_empty() || !part.chars().all(|c| c.is_ascii_digit()) {
                return None;
            }
            *slot = part.parse().ok()?;
        }
        if pre.is_some() && parts.len() != 3 {
            return None;
        }
        let [major, minor, patch] = nums;
        Some((
            Self {
                major,
                minor,
                patch,
                pre,
            },
            parts.len(),
        ))
    }

    fn core(&self) -> (u64, u64, u64) {
        (self.major, self.minor, self.patch)
    }

    /// The major part, for telling a major update from a minor one.
    pub fn major(&self) -> u64 {
        self.major
    }

    /// The minor part, for telling a minor update from a patch.
    pub fn minor(&self) -> u64 {
        self.minor
    }
}

impl PartialOrd for Version {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for Version {
    /// Semver precedence: a pre-release sorts before its release, and two pre-releases compare
    /// identifier by identifier ([`cmp_pre`]). Build metadata is not kept, so never compared.
    /// Updates are decided by this order, so `beta.9` must not outrank `beta.10`.
    fn cmp(&self, other: &Self) -> Ordering {
        self.core()
            .cmp(&other.core())
            .then_with(|| match (&self.pre, &other.pre) {
                (None, None) => Ordering::Equal,
                (None, Some(_)) => Ordering::Greater,
                (Some(_), None) => Ordering::Less,
                (Some(a), Some(b)) => cmp_pre(a, b),
            })
    }
}

fn is_numeric(id: &str) -> bool {
    id.bytes().all(|b| b.is_ascii_digit())
}

/// A semver identifier: non-empty, `[0-9A-Za-z-]`.
fn identifier_ok(id: &str) -> bool {
    !id.is_empty() && id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
}

/// Pre-release identifiers: dot-separated, each an [`identifier_ok`] one, a numeric one without
/// a leading zero. Anything else (a `/`, `..`, an empty part) is no version: the text becomes
/// a folder name of the install.
fn pre_identifiers_ok(text: &str) -> bool {
    text.split('.')
        .all(|id| identifier_ok(id) && !(is_numeric(id) && id.len() > 1 && id.starts_with('0')))
}

/// Build identifiers: as pre-release ones, but a leading zero is allowed.
fn build_identifiers_ok(text: &str) -> bool {
    text.split('.').all(identifier_ok)
}

/// Precedence of two pre-releases already checked by [`pre_identifiers_ok`]: numeric
/// identifiers as numbers and below alphanumeric ones, alphanumeric as ASCII text, and the
/// shorter list below the longer one it prefixes.
fn cmp_pre(a: &str, b: &str) -> Ordering {
    let (mut a, mut b) = (a.split('.'), b.split('.'));
    loop {
        let order = match (a.next(), b.next()) {
            (None, None) => return Ordering::Equal,
            (None, Some(_)) => return Ordering::Less,
            (Some(_), None) => return Ordering::Greater,
            // No leading zeros, so a longer number is the larger one.
            (Some(x), Some(y)) => match (is_numeric(x), is_numeric(y)) {
                (true, true) => x.len().cmp(&y.len()).then_with(|| x.cmp(y)),
                (true, false) => Ordering::Less,
                (false, true) => Ordering::Greater,
                (false, false) => x.cmp(y),
            },
        };
        if order != Ordering::Equal {
            return order;
        }
    }
}

/// Whether `version` reads as semver (`1.2.3`).
pub fn check_version(version: &str) -> Result<(), String> {
    match Version::parse(version) {
        Some(_) => Ok(()),
        None => Err(format!("version {version:?} must be semver (1.2.3)")),
    }
}

/// A comparator as a test on a version.
type Test = Box<dyn Fn(&Version) -> bool>;

/// The operators a comparator may start with, longest first so `>=` is not read as `>`.
const OPERATORS: [&str; 7] = [">=", "<=", ">", "<", "=", "^", "~"];

/// The version a range names, possibly partial: `1`, `1.2`, `1.2.3[-pre]`, where `x`, `X` or
/// `*` stands for a part left open (`1.x`, `1.2.*`, `*`); with how many parts are fixed
/// (0 to 3), the open ones read as 0.
fn bound(text: &str) -> Option<(Version, usize)> {
    if text.contains(['-', '+']) {
        return Version::partial(text);
    }
    let parts: Vec<&str> = text.split('.').collect();
    let open = |p: &&str| matches!(*p, "x" | "X" | "*");
    let fixed = parts.iter().position(open).unwrap_or(parts.len());
    if parts.len() > 3 || !parts[fixed..].iter().all(open) {
        return None;
    }
    if fixed == 0 {
        let any = Version {
            major: 0,
            minor: 0,
            patch: 0,
            pre: None,
        };
        return Some((any, 0));
    }
    Version::partial(&parts[..fixed].join("."))
}

/// The lowest version above every one a partial `bound` of `fixed` parts (1 or 2) names:
/// `2.0.0` for `1`, `1.3.0` for `1.2`.
fn above(bound: &Version, fixed: usize) -> (u64, u64, u64) {
    match fixed {
        1 => (bound.major + 1, 0, 0),
        _ => (bound.major, bound.minor + 1, 0),
    }
}

/// One comparator, as a test on a version. A partial bound reads as npm reads it: `>1.2` is
/// `>=1.3.0`, `<=1.2` is `<1.3.0`, `=1.2` and `1.2` are `>=1.2.0 <1.3.0`.
fn comparator(text: &str) -> Option<Test> {
    let (op, rest) = OPERATORS
        .iter()
        .find_map(|op| text.strip_prefix(op).map(|rest| (*op, rest)))
        .unwrap_or(("", text));
    let (low, fixed) = bound(rest)?;
    if fixed == 0 {
        // `*`, `>=*`, `^x`: any version; `>*` and `<*`: none, as npm reads them.
        let any = !matches!(op, ">" | "<");
        return Some(Box::new(move |_| any));
    }
    if fixed == 3 && !matches!(op, "^" | "~") {
        return Some(match op {
            ">=" => Box::new(move |v| *v >= low),
            "<=" => Box::new(move |v| *v <= low),
            ">" => Box::new(move |v| *v > low),
            "<" => Box::new(move |v| *v < low),
            _ => Box::new(move |v| *v == low),
        });
    }
    let high = match op {
        ">=" => return Some(Box::new(move |v| *v >= low)),
        "<" => return Some(Box::new(move |v| v.core() < low.core())),
        ">" => {
            let floor = above(&low, fixed);
            return Some(Box::new(move |v| v.core() >= floor));
        }
        "<=" => {
            let ceiling = above(&low, fixed);
            return Some(Box::new(move |v| v.core() < ceiling));
        }
        // `^0.2.3` stays below 0.3.0, `^1.2` below 2.0.0, as npm does.
        "^" if low.major > 0 || fixed == 1 => (low.major + 1, 0, 0),
        "^" if low.minor > 0 || fixed == 2 => (0, low.minor + 1, 0),
        "^" => (0, 0, low.patch + 1),
        "~" if fixed == 3 => (low.major, low.minor + 1, 0),
        // `=1.2`, `1.2`, `~1.2`: the versions the bound names.
        _ => above(&low, fixed),
    };
    Some(Box::new(move |v| *v >= low && v.core() < high))
}

/// The comparators of one `||` alternative, an operator written apart from its version
/// (`>= 1.2.0`) read as one; `None` for an operator with nothing after it.
fn comparators(alternative: &str) -> Option<Vec<String>> {
    let mut out = Vec::new();
    let mut words = alternative.split_whitespace();
    while let Some(word) = words.next() {
        if OPERATORS.contains(&word) {
            out.push(format!("{word}{}", words.next()?));
        } else {
            out.push(word.to_owned());
        }
    }
    Some(out)
}

/// Whether `version` falls in `range`; `None` when either cannot be read.
pub fn satisfies(range: &str, version: &str) -> Option<bool> {
    let version = Version::parse(version)?;
    let mut any = false;
    for alternative in range.split("||") {
        let tests: Vec<_> = comparators(alternative)?
            .iter()
            .map(|c| comparator(c))
            .collect::<Option<_>>()?;
        if tests.is_empty() {
            return None;
        }
        any |= tests.iter().all(|t| t(&version));
    }
    Some(any)
}

/// Whether `range` is one [`satisfies`] understands.
pub fn is_range(range: &str) -> bool {
    satisfies(range, "0.0.0").is_some()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn versions() {
        assert!(check_version("1.2.3").is_ok());
        assert!(check_version("1.2.3-beta.1+sha").is_ok());
        for bad in ["1.2", "1.2.x", "v1.2.3", "1.2.3-", "", "1..3", "1.2.3.4"] {
            assert!(check_version(bad).is_err(), "{bad}");
        }
        let v = |s| Version::parse(s).unwrap_or_else(|| panic!("{s}"));
        assert!(v("1.2.3-beta") < v("1.2.3"));
        assert!(v("1.10.0") > v("1.9.9"));
    }

    #[test]
    fn identifiers_that_are_not_semver_are_refused() {
        for bad in [
            "1.0.0+x/../../../../Startup",
            "1.0.0-a/../../x",
            "1.0.0-a\\b",
            "1.0.0-..",
            "1.0.0-a..b",
            "1.0.0-.a",
            "1.0.0-01",
            "1.0.0-beta.01",
            "1.0.0+",
            "1.0.0+a..b",
            "1.0.0+a b",
            "1.0.0-a+b/c",
            "1.0.0-é",
        ] {
            assert!(check_version(bad).is_err(), "{bad}");
        }
        for ok in [
            "1.0.0-0",
            "1.0.0-a-b.1",
            "1.0.0+001",
            "1.0.0-rc.1+build.5-x",
        ] {
            assert!(check_version(ok).is_ok(), "{ok}");
        }
    }

    #[test]
    fn pre_releases_have_semver_precedence() {
        let v = |s| Version::parse(s).unwrap_or_else(|| panic!("{s}"));
        // The order of semver.org's own example.
        let ordered = [
            "1.0.0-alpha",
            "1.0.0-alpha.1",
            "1.0.0-alpha.beta",
            "1.0.0-beta",
            "1.0.0-beta.2",
            "1.0.0-beta.9",
            "1.0.0-beta.10",
            "1.0.0-beta.11",
            "1.0.0-rc.1",
            "1.0.0",
        ];
        for pair in ordered.windows(2) {
            assert!(v(pair[0]) < v(pair[1]), "{} < {}", pair[0], pair[1]);
        }
        assert_eq!(
            v("1.0.0-beta.1+a").cmp(&v("1.0.0-beta.1+b")),
            Ordering::Equal
        );
    }

    #[test]
    fn ranges() {
        let yes = |r, v| assert_eq!(satisfies(r, v), Some(true), "{r} {v}");
        let no = |r, v| assert_eq!(satisfies(r, v), Some(false), "{r} {v}");
        yes(">=1.2.0 <2.0.0", "1.4.0");
        no(">=1.2.0 <2.0.0", "2.0.0");
        no(">=1.2.0 <2.0.0", "1.1.9");
        yes("^1.2", "1.9.0");
        no("^1.2", "2.0.0");
        yes("^0.2.3", "0.2.9");
        no("^0.2.3", "0.3.0");
        yes("~1.2.3", "1.2.9");
        no("~1.2.3", "1.3.0");
        yes("1.2.3", "1.2.3");
        no("1.2.3", "1.2.4");
        yes("<1.0.0 || >=2.0.0", "2.1.0");
        yes("*", "9.9.9");
        for bad in ["", "latest", ">=", "^y", "1.2 <", "||", "1.x.3", "1.2.3.x"] {
            assert_eq!(satisfies(bad, "1.0.0"), None, "{bad:?}");
            assert!(!is_range(bad), "{bad:?}");
        }
        assert_eq!(satisfies("^1.0.0", "1.0"), None);
    }

    /// An operator written apart from its version, as npm allows: not "not understood".
    #[test]
    fn an_operator_may_stand_apart_from_its_version() {
        assert_eq!(satisfies(">= 1.2.0", "1.4.0"), Some(true));
        assert_eq!(satisfies(">= 1.2.0 < 2.0.0", "2.0.0"), Some(false));
        assert_eq!(satisfies("^ 1.2.0 || = 3.0.0", "3.0.0"), Some(true));
        assert!(is_range("~ 1.2"));
    }

    /// Partial bounds and `x` wildcards read as npm reads them.
    #[test]
    fn partial_bounds_name_every_version_they_cover() {
        let yes = |r, v| assert_eq!(satisfies(r, v), Some(true), "{r} {v}");
        let no = |r, v| assert_eq!(satisfies(r, v), Some(false), "{r} {v}");
        no(">1.2", "1.2.5");
        yes(">1.2", "1.3.0");
        no(">1", "1.9.9");
        yes(">1", "2.0.0");
        yes("<=1.2", "1.2.9");
        no("<=1.2", "1.3.0");
        yes("<=1", "1.9.9");
        no("<=1", "2.0.0");
        yes("=1.2", "1.2.7");
        no("=1.2", "1.3.0");
        yes(">=1.2", "1.2.0");
        no("<1.2", "1.2.0");
        yes("<1.2", "1.1.9");
        yes("1.x", "1.9.0");
        no("1.x", "2.0.0");
        yes("1.2.*", "1.2.4");
        no("1.2.X", "1.3.0");
        yes(">=1.x", "1.0.0");
        yes("^x", "0.0.1");
        no(">*", "1.0.0");
    }
}
