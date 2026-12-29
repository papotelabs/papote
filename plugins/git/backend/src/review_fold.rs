//! Folded files of a review (wiki: Git plugin › Review): `review.open` marks a row `folded` when
//! the view should show it collapsed, its diff loaded only on demand (`review.file` answers a
//! folded file as any other). A row is folded, in this order, by:
//! - `pattern`: the setting `reviewFold` (`fold_glob.rs`) names its path; `folded.pattern` is the
//!   pattern that matched;
//! - `rename`: the setting `reviewFoldRenames` is on and the file is a rename with no edit
//!   (similarity 100);
//! - `large`: the setting `reviewFoldLarge` is on and a side of the file is above the diff size
//!   limit (`maxDiffKB`), the rule `review.file` calls `tooLarge`.
//!
//! `review.foldTest { path }` says which pattern would fold a path: `{ state: "ok", path, folded,
//! reason?, pattern? }`. Only the patterns can be tried from a path: a rename or a size is a fact
//! of a review.

use std::collections::HashMap;

use papote_plugin_sdk::Args;
use serde_json::{Value, json};

use crate::compare::{self, one_line};
use crate::fold_glob::FoldRules;
use crate::git::Git;
use crate::limits::Limits;
use crate::review::Target;
use crate::sides::{Object, parse_batch_check};

/// `review.foldTest`: which pattern of the setting would fold a path.
pub const FOLD_TEST: &str = "review.foldTest";

/// The similarity of each renamed or copied file (by its new path), from `--name-status -z` output.
fn similarities(output: &[u8]) -> HashMap<String, u32> {
    let text = String::from_utf8_lossy(output);
    let mut parts = text.split('\0');
    let mut found = HashMap::new();
    while let Some(status) = parts.next() {
        let status = status.trim_start_matches(['\n', '\r']);
        if status.starts_with(['R', 'C']) {
            parts.next();
            if let (Some(to), Ok(score)) = (parts.next(), status[1..].parse::<u32>()) {
                found.insert(to.to_owned(), score);
            }
        } else if !status.is_empty() {
            parts.next();
        }
    }
    found
}

fn renamed_unedited(git: &mut Git, t: &Target, rows: &[Value]) -> Result<Vec<bool>, String> {
    if !rows.iter().any(|r| r["letter"] == "R") {
        return Ok(vec![false; rows.len()]);
    }
    let mut args = compare::diff_base(crate::limits::Whitespace::All);
    args.extend(["--name-status", "-z", &t.merge_base]);
    if let Some(head) = &t.head {
        args.push(head);
    }
    args.push("--");
    let scores = similarities(&git.ok(&args)?);
    Ok(rows.iter().map(|r| r["letter"] == "R" && r["path"].as_str().and_then(|p| scores.get(p)) == Some(&100)).collect())
}

/// For each row, whether a side is above the diff limit; false for what cannot be sized.
fn too_large(git: &mut Git, limits: &Limits, t: &Target, rows: &[Value]) -> Result<Vec<bool>, String> {
    let limit = limits.max_diff_bytes as u64;
    let per_row = if t.head.is_some() { 2 } else { 1 };
    let sizable: Vec<usize> = (0..rows.len())
        .filter(|i| rows[*i]["path"].as_str().is_some_and(|p| one_line(p).is_ok()) && rows[*i]["from"].as_str().is_none_or(|p| one_line(p).is_ok()))
        .collect();
    let mut stdin = String::new();
    for i in &sizable {
        let path = rows[*i]["path"].as_str().unwrap_or_default();
        let base = rows[*i]["from"].as_str().unwrap_or(path);
        stdin.push_str(&format!("{}:{base}\n", t.merge_base));
        if let Some(head) = &t.head {
            stdin.push_str(&format!("{head}:{path}\n"));
        }
    }
    let mut flags = vec![false; rows.len()];
    if sizable.is_empty() {
        return Ok(flags);
    }
    let objects = parse_batch_check(&git.ok_with(&["cat-file", "--batch-check=%(objecttype) %(objectsize)"], Some(stdin.as_bytes()))?);
    let size = |object: Option<&Object>| if let Some(Object::Blob(n)) = object { *n } else { 0 };
    for (k, i) in sizable.iter().enumerate() {
        let a = size(objects.get(k * per_row));
        let b = if t.head.is_some() {
            size(objects.get(k * per_row + 1))
        } else {
            let path = rows[*i]["path"].as_str().unwrap_or_default();
            git.host().file_size(&format!("{}/{path}", git.cwd)).unwrap_or(0)
        };
        flags[*i] = a.max(b) > limit;
    }
    Ok(flags)
}

/// Sets `folded` on the rows the settings fold.
pub(crate) fn mark(git: &mut Git, limits: &Limits, t: &Target, rows: &mut [Value]) -> Result<(), String> {
    let rules = FoldRules::parse(limits.review_fold.iter().map(String::as_str));
    let by_pattern: Vec<Option<String>> = rows.iter().map(|r| r["path"].as_str().and_then(|p| rules.folding(p)).map(str::to_owned)).collect();
    let mut renames = vec![false; rows.len()];
    if limits.review_fold_renames {
        renames = renamed_unedited(git, t, rows)?;
    }
    let mut large = vec![false; rows.len()];
    if limits.review_fold_large {
        // Sized only the rows nothing else folds: a lockfile's size is not asked.
        let open: Vec<usize> = (0..rows.len()).filter(|i| by_pattern[*i].is_none() && !renames[*i]).collect();
        let asked: Vec<Value> = open.iter().map(|i| rows[*i].clone()).collect();
        for (k, flag) in too_large(git, limits, t, &asked)?.into_iter().enumerate() {
            large[open[k]] = flag;
        }
    }
    for (i, row) in rows.iter_mut().enumerate() {
        if let Some(pattern) = &by_pattern[i] {
            row["folded"] = json!({ "reason": "pattern", "pattern": pattern });
        } else if renames[i] {
            row["folded"] = json!({ "reason": "rename" });
        } else if large[i] {
            row["folded"] = json!({ "reason": "large" });
        }
    }
    Ok(())
}

/// `review.foldTest { path }`: `{ state: "ok", path, folded, reason?, pattern? }`.
pub fn fold_test(limits: &Limits, params: &Value) -> Result<Value, String> {
    let args = Args::new(params);
    args.only(&["path"])?;
    let path = args.string("path")?;
    let rules = FoldRules::parse(limits.review_fold.iter().map(String::as_str));
    Ok(match rules.folding(path) {
        Some(pattern) => json!({ "state": "ok", "path": path, "folded": true, "reason": "pattern", "pattern": pattern }),
        None => json!({ "state": "ok", "path": path, "folded": false }),
    })
}
