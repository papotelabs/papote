//! The matcher of `reviewFold` (`fold_glob.rs`): its syntax, the last-match rule, the defaults and
//! hostile patterns and paths.

use std::time::{Duration, Instant};

use serde_json::{Value, json};

use crate::fold_glob::{DEFAULT_PATTERNS, FoldRules, MAX_PATTERN, MAX_PATTERNS};
use crate::limits::Limits;

fn rules<S: AsRef<str>>(lines: &[S]) -> FoldRules {
    FoldRules::parse(lines.iter().map(AsRef::as_ref))
}

fn folds<S: AsRef<str>>(lines: &[S], path: &str) -> bool {
    rules(lines).folding(path).is_some()
}

#[test]
fn a_double_star_segment_spans_folders_none_included() {
    let r = rules(&["**/Cargo.lock"]);
    for path in ["Cargo.lock", "a/Cargo.lock", "a/b/c/Cargo.lock"] {
        assert_eq!(r.folding(path), Some("**/Cargo.lock"), "{path}");
    }
    for path in ["Cargo.lock.bak", "a/Cargo.lockx", "a/xCargo.lock", "Cargo.lock/a"] {
        assert_eq!(r.folding(path), None, "{path}");
    }
    assert!(folds(&["a/**/b.txt"], "a/b.txt"));
    assert!(folds(&["a/**/b.txt"], "a/x/y/b.txt"));
    assert!(!folds(&["a/**/b.txt"], "x/a/b.txt"));
}

#[test]
fn a_trailing_double_star_needs_something_inside() {
    assert!(folds(&["dist/**"], "dist/a.js"));
    assert!(folds(&["dist/**"], "dist/x/y/z.js"));
    assert!(!folds(&["dist/**"], "dist"));
    assert!(!folds(&["dist/**"], "src/dist/a.js"), "anchored at the top");
    assert!(folds(&["**/dist/**"], "src/dist/a.js"));
    assert!(folds(&["**/dist/**"], "dist/a.js"));
    assert!(!folds(&["**/dist/**"], "distant/a.js"));
}

#[test]
fn a_trailing_slash_names_a_folder_and_what_is_in_it() {
    assert!(folds(&["dist/"], "dist/a.js"));
    assert!(folds(&["dist/"], "dist/x/y.js"));
    assert!(!folds(&["dist/"], "dist"));
    assert!(!folds(&["dist/"], "other/dist/a.js"));
}

#[test]
fn a_star_stays_inside_one_name() {
    assert!(folds(&["src/*.rs"], "src/a.rs"));
    assert!(!folds(&["src/*.rs"], "src/a/b.rs"));
    assert!(!folds(&["src/*.rs"], "a/src/b.rs"));
    assert!(folds(&["*.min.js"], "app.min.js"));
    assert!(!folds(&["*.min.js"], "static/app.min.js"), "no slash: the top only");
    assert!(folds(&["**/*.min.js"], "static/app.min.js"));
    assert!(folds(&["a*b*c"], "aXXbYYc") && folds(&["a*b*c"], "abc"));
    assert!(!folds(&["a*b*c"], "aXXbYY"));
    assert!(folds(&["*"], "x") && !folds(&["*"], "x/y"));
}

#[test]
fn a_double_star_inside_a_name_is_a_star_and_a_question_mark_is_one_character() {
    assert!(folds(&["a**b"], "aXXb"));
    assert!(!folds(&["a**b"], "a/b"));
    assert!(folds(&["f?.txt"], "f1.txt"));
    assert!(!folds(&["f?.txt"], "f.txt"));
    assert!(!folds(&["f?.txt"], "f12.txt"));
    assert!(folds(&["**"], "any/path/at/all.txt"), "** alone matches everything");
}

#[test]
fn case_counts_and_brackets_and_backslashes_are_plain() {
    assert!(!folds(&["Cargo.lock"], "cargo.lock"));
    assert!(folds(&["a[1].txt"], "a[1].txt"));
    assert!(!folds(&["a[1].txt"], "a1.txt"));
    assert!(folds(&["a\\b"], "a\\b"));
    assert!(folds(&["ü*"], "über.txt"), "characters, not bytes");
    assert!(folds(&["?.txt"], "é.txt"));
}

#[test]
fn a_leading_slash_is_dropped_and_a_pattern_is_trimmed() {
    assert!(folds(&["/Cargo.lock"], "Cargo.lock"));
    assert!(!folds(&["/Cargo.lock"], "a/Cargo.lock"));
    assert!(folds(&["  Cargo.lock  "], "Cargo.lock"));
    assert_eq!(rules(&["/dist/**"]).folding("dist/a"), Some("/dist/**"), "the text is as written");
}

#[test]
fn a_bang_unfolds_and_the_last_match_wins() {
    let lines = ["**/dist/**", "!dist/keep.js"];
    assert!(folds(&lines, "dist/a.js"));
    assert!(!folds(&lines, "dist/keep.js"));
    // Reversed, the fold comes last and wins.
    assert!(folds(&["!dist/keep.js", "**/dist/**"], "dist/keep.js"));
    // Folded again after the exception.
    assert_eq!(rules(&["**/dist/**", "!dist/keep.js", "dist/keep.js"]).folding("dist/keep.js"), Some("dist/keep.js"));
    // A bang alone has no effect, and space after it is allowed.
    assert!(folds(&["*.js", "!"], "a.js"));
    assert!(!folds(&["*.js", "! a.js"], "a.js"));
    // What folds is the last matching pattern, as written.
    assert_eq!(rules(&["**", "*.js"]).folding("a.js"), Some("*.js"));
}

#[test]
fn blank_entries_and_comments_are_ignored() {
    let r = rules(&["", "   ", "# a comment", "#Cargo.lock", "Cargo.lock", "\t"]);
    assert_eq!(r.folding("Cargo.lock"), Some("Cargo.lock"));
    assert_eq!(r.folding("# a comment"), None);
    assert_eq!(rules::<&str>(&[]).folding("a"), None);
    assert_eq!(rules(&["/", "//", "!/"]).folding("a"), None, "nothing left of them");
}

#[test]
fn the_defaults_fold_what_they_name() {
    let r = FoldRules::parse(DEFAULT_PATTERNS);
    for path in [
        "pnpm-lock.yaml",
        "web/pnpm-lock.yaml",
        "package-lock.json",
        "a/b/package-lock.json",
        "Cargo.lock",
        "crates/x/Cargo.lock",
        "app.min.js",
        "static/js/app.min.js",
        "src/api.gen.ts",
        "dist/index.js",
        "packages/a/dist/x/y.js",
    ] {
        assert!(r.folding(path).is_some(), "{path}");
    }
    for path in ["Cargo.toml", "src/main.rs", "package.json", "src/app.js", "src/api.ts", "docs/dist.md", "src/distribution/a.js", "yarn.lock"] {
        assert_eq!(r.folding(path), None, "{path}");
    }
}

#[test]
fn the_defaults_are_the_manifests_and_the_limits() {
    let manifest: Value = serde_json::from_str(include_str!("../../../plugin.json")).unwrap();
    assert_eq!(manifest["settings"]["reviewFold"]["default"], json!(DEFAULT_PATTERNS));
    assert_eq!(manifest["settings"]["reviewFoldRenames"]["default"], true);
    assert_eq!(manifest["settings"]["reviewFoldLarge"]["default"], true);
    let limits = Limits::default();
    assert_eq!(limits.review_fold, DEFAULT_PATTERNS.map(str::to_owned).to_vec());
    assert!(limits.review_fold_renames && limits.review_fold_large);
}

#[test]
fn the_settings_replace_the_list_and_flip_the_rules() {
    let mut limits = Limits::default();
    limits.apply(&json!({ "reviewFold": ["a/**", 7, null, "b.txt"], "reviewFoldRenames": false, "reviewFoldLarge": false }));
    assert_eq!(limits.review_fold, ["a/**", "b.txt"], "what is not text is dropped");
    assert!(!limits.review_fold_renames && !limits.review_fold_large);
    limits.apply(&json!({ "reviewFold": [] }));
    assert!(limits.review_fold.is_empty(), "an empty list folds nothing");
    limits.apply(&json!({ "reviewFold": "not a list", "reviewFoldRenames": "yes" }));
    assert!(limits.review_fold.is_empty() && !limits.review_fold_renames, "a wrong type changes nothing");
    limits.apply(&json!({ "reviewFold": vec!["x"; MAX_PATTERNS + 50] }));
    assert_eq!(limits.review_fold.len(), MAX_PATTERNS);
}

#[test]
fn odd_paths_are_never_folded_and_never_panic() {
    let r = rules(&["**"]);
    for path in ["", "/", "a//b", "/a", "a/", "a/b/", "//"] {
        assert_eq!(r.folding(path), None, "{path:?}");
    }
    assert!(r.folding("..").is_some() && r.folding("a/../b").is_some(), "dots are names");
    assert!(r.folding("a b/ü/😀.txt").is_some());
    assert_eq!(r.folding(&"a/".repeat(3000)), None, "a path above the limit is not matched");
    assert!(r.folding(&format!("{}x", "a/".repeat(1000))).is_some());
    assert!(r.folding("a\0b\nc").is_some(), "control characters are characters");
}

#[test]
fn too_long_patterns_and_too_many_are_dropped() {
    assert_eq!(rules(&[&"a".repeat(MAX_PATTERN + 1)]).folding(&"a".repeat(MAX_PATTERN + 1)), None);
    assert!(folds(&[&"a".repeat(MAX_PATTERN)], &"a".repeat(MAX_PATTERN)));
    let many: Vec<String> = (0..MAX_PATTERNS + 10).map(|i| format!("f{i}")).collect();
    let r = FoldRules::parse(many.iter().map(String::as_str));
    assert!(r.folding(&format!("f{}", MAX_PATTERNS - 1)).is_some());
    assert!(r.folding(&format!("f{}", MAX_PATTERNS)).is_none());
}

#[test]
fn pathological_patterns_finish_fast() {
    let start = Instant::now();
    let name = "a".repeat(4000);
    let stars = format!("{}b", "a*".repeat(250));
    assert!(!folds(&[&stars], &name));
    assert!(!folds(&[&format!("**/{}", "*a".repeat(250))], &format!("{name}b")));
    // Many `**` segments against a deep path, and a path that nearly matches.
    let deep = "**/".repeat(170) + "z";
    let path = "a/".repeat(1500) + "y";
    assert!(!folds(&[&deep], &path));
    assert!(folds(&[&deep], &(path.clone() + "/z")));
    let alternating = "*/**/".repeat(100) + "z";
    assert!(!folds(&[&alternating], &path));
    // Every pattern at once.
    let hostile: Vec<String> = (0..MAX_PATTERNS).map(|_| stars.clone()).collect();
    let r = FoldRules::parse(hostile.iter().map(String::as_str));
    assert_eq!(r.folding(&"a".repeat(600)), None);
    assert!(start.elapsed() < Duration::from_secs(20), "took {:?}", start.elapsed());
}
