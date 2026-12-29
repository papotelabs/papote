//! The digest of a Vitest output, from what [`super::vitest`] read. A passing run is its counts
//! between the text around it. A failing one starts with the counts, then lists the distinct
//! errors (failed suites, unhandled errors, failed tests; the most shared first): whole entries
//! while half of the budget lasts, then one line each, those that differ only in their diff
//! folded and every test file with a failure represented before a file gets a second line, then
//! a count of the rest: a hundred distinct errors still make one short reply, and a failure
//! alone in its file is not lost among them. The text outside the runs comes last.

use super::compact::{clip_chars, plural, thousands};
use super::vitest::{Budget, Counts, Group, Kept, Kind, Report, Run};
use std::collections::{HashMap, HashSet};

/// The digest of `report` within `budget`; `failing` is what its summaries say.
pub(super) fn render(report: &Report, failing: bool, reader: &str, budget: Budget) -> String {
    let many = report.runs.len() > 1;
    let mut out: Vec<String> = report.runs.iter().map(|r| run_line(r, many)).collect();
    let pre = kept(&report.pre, budget.chars / 8, reader);
    let post = kept(&report.post, budget.chars / 8, reader);
    if !failing {
        return [pre, out, post].concat().join("\n");
    }
    out.extend(notes(report));
    let around = pre.len() + post.len() + 1;
    let left = Budget {
        chars: (budget
            .chars
            .saturating_sub(size(&out) + size(&pre) + size(&post)))
        .max(budget.chars / 2),
        lines: budget.lines.saturating_sub(out.len() + around).max(6),
    };
    out.extend(errors(report, reader, left));
    if around > 1 {
        out.push("Output outside the Vitest run:".into());
        out.extend(pre);
        out.extend(post);
    }
    let most = budget.lines.max(2);
    if out.len() > most {
        out.truncate(most - 1);
        out.push(format!("[… cut at {most} lines …]"));
    }
    out.join("\n")
}

/// The characters `lines` take, line breaks included.
fn size(lines: &[String]) -> usize {
    lines.iter().map(|l| l.chars().count() + 1).sum()
}

/// `Vitest v5.1.2: 3 of 4 test files failed · 11 of 14 tests failed, 1 skipped · 227ms`.
fn run_line(run: &Run, many: bool) -> String {
    let (version, folder) = run.header.split_once(' ').unwrap_or((&run.header, ""));
    let mut parts = vec![
        count_words(&run.files, "test file"),
        count_words(&run.tests, "test"),
    ];
    if run.errors > 0 {
        parts.push(format!(
            "{} unhandled error{}",
            thousands(run.errors),
            plural(run.errors)
        ));
    }
    parts.push(run.duration.clone());
    let place = if many && !folder.is_empty() {
        format!(" in {folder}")
    } else {
        String::new()
    };
    format!("Vitest {version}{place}: {}", parts.join(" · "))
}

fn count_words(c: &Counts, noun: &str) -> String {
    let mut words = if c.failed > 0 {
        format!(
            "{} of {} {noun}s failed",
            thousands(c.failed),
            thousands(c.total)
        )
    } else {
        format!("{} {noun}{} passed", thousands(c.passed), plural(c.passed))
    };
    if c.skipped > 0 {
        words.push_str(&format!(", {} skipped", thousands(c.skipped)));
    }
    words
}

/// What the summaries count that the failure sections do not hold, or the reverse.
fn notes(report: &Report) -> Vec<String> {
    let sum = |of: fn(&Run) -> usize| report.runs.iter().map(of).sum::<usize>();
    let (failed, errors) = (sum(|r| r.tests.failed), sum(|r| r.errors));
    let (found, unhandled) = (
        report.found[Kind::Test as usize],
        report.found[Kind::Unhandled as usize],
    );
    let mut out = Vec::new();
    if found < failed {
        out.push(format!(
            "{} of the {} failed tests were not found in the output.",
            thousands(failed - found),
            thousands(failed)
        ));
    } else if found > failed {
        out.push(format!(
            "The output holds {} FAIL lines for {} failed tests: a test may hold several \
             errors, or print such lines itself.",
            thousands(found),
            thousands(failed)
        ));
    }
    if unhandled < errors {
        out.push(format!(
            "{} of the {} unhandled errors were not found in the output.",
            thousands(errors - unhandled),
            thousands(errors)
        ));
    }
    out
}

/// Errors of the one-line part that share kind, message, place and test file: one entry.
struct Fold<'a> {
    /// The most shared of them.
    first: &'a Group,
    /// Their tests, and how many errors (different diffs) they are.
    count: usize,
    diffs: usize,
    /// The test files of their tests.
    files: Vec<&'a str>,
}

/// The distinct errors within `budget`: whole entries while half of it lasts, then one line for
/// each [`Fold`] of the others (first the most shared error of each test file that no entry
/// represents yet, then the rest by share), then what was not listed and how to read an error.
fn errors(report: &Report, reader: &str, budget: Budget) -> Vec<String> {
    let total = report.groups.len() + report.unlisted.0;
    let mut out = vec![format!(
        "{} distinct error{}, most shared first:",
        thousands(total),
        plural(total)
    )];
    // The test files that a listed error represents.
    let mut seen: HashSet<&str> = HashSet::new();
    let (mut used, mut whole) = (size(&out), 0);
    for g in &report.groups {
        let entry = whole_entry(whole + 1, g);
        let fits =
            used + size(&entry) <= budget.chars / 2 && out.len() + entry.len() <= budget.lines / 2;
        if whole > 0 && !fits {
            break;
        }
        used += size(&entry);
        out.extend(entry);
        seen.extend(g.files.iter().map(String::as_str));
        whole += 1;
    }
    let mut folds: Vec<Fold> = Vec::new();
    let mut index = HashMap::new();
    for g in &report.groups[whole..] {
        let key = (g.kind, &g.message, &g.place, g.files.first());
        let at = *index.entry(key).or_insert(folds.len());
        if at == folds.len() {
            folds.push(Fold {
                first: g,
                count: 0,
                diffs: 0,
                files: Vec::new(),
            });
        }
        let fold = &mut folds[at];
        fold.count += g.count;
        fold.diffs += 1;
        for file in g.files.iter().map(String::as_str) {
            if !fold.files.contains(&file) {
                fold.files.push(file);
            }
        }
    }
    folds.sort_by_key(|f| (f.first.kind, usize::MAX - f.count, f.first.line));
    let mut covered = seen.clone();
    let (first, others): (Vec<&Fold>, Vec<&Fold>) = folds.iter().partition(|fold| {
        let new = fold.files.iter().any(|file| !covered.contains(file));
        covered.extend(&fold.files);
        new
    });
    // Distinct errors and their tests not listed, by kind.
    let mut rest = [(0, 0); 3];
    rest[Kind::Test as usize] = report.unlisted;
    let mut listing = true;
    for (i, fold) in first.into_iter().chain(others).enumerate() {
        let new = fold.files.iter().find(|file| !seen.contains(*file));
        let entry = [short_entry(whole + i + 1, fold, new.or(fold.files.first()))];
        listing &= used + size(&entry) <= budget.chars.saturating_sub(200)
            && out.len() + 2 <= budget.lines;
        if listing {
            used += size(&entry);
            out.extend(entry);
            seen.extend(&fold.files);
        } else {
            let left = &mut rest[fold.first.kind as usize];
            *left = (left.0 + fold.diffs, left.1 + fold.count);
        }
    }
    let labels = ["failed suites", "unhandled errors", "failed tests"];
    let mut left: Vec<String> = (rest.iter().zip(labels))
        .filter(|((distinct, _), _)| *distinct > 0)
        .map(|((distinct, count), label)| {
            format!("{} in {} {label}", thousands(*distinct), thousands(*count))
        })
        .collect();
    let files = report.files.len().saturating_sub(seen.len());
    if files > 0 {
        left.push(format!(
            "{} test file{} with no error listed",
            thousands(files),
            plural(files)
        ));
    }
    out.push(if left.is_empty() {
        format!("Each \"line N\" is where an error starts in the full output ({reader}).")
    } else {
        format!(
            "[… more distinct errors not listed ({}): the failures start at line {} of the \
             full output ({reader}) …]",
            left.join(", "),
            report.failures_at.unwrap_or(1)
        )
    });
    out
}

/// `138 tests`, `failed suite`, `unhandled error`.
fn share(kind: Kind, count: usize) -> String {
    let noun = match kind {
        Kind::Suite => "failed suite",
        Kind::Unhandled => "unhandled error",
        Kind::Test => "test",
    };
    if count == 1 && kind != Kind::Test {
        return noun.to_owned();
    }
    format!("{} {noun}{}", thousands(count), plural(count))
}

/// `at file:line:col · line N`: where the error was thrown, and where its block starts.
fn place(g: &Group) -> String {
    match &g.place {
        Some(place) => format!("at {place} · line {}", g.line),
        None => format!("line {}", g.line),
    }
}

fn message(g: &Group) -> &str {
    if g.message.is_empty() {
        "(no message)"
    } else {
        &g.message
    }
}

/// An error in full: its message, the expected and received values, one test, its place.
fn whole_entry(n: usize, g: &Group) -> Vec<String> {
    let mut first = format!("{n}. {}: {}", share(g.kind, g.count), message(g));
    if g.more_lines > 0 {
        first.push_str(&format!(" [+{} lines]", g.more_lines));
    }
    if g.varies {
        first.push_str(" (an address, a local port or a duration differs between them)");
    }
    let mut out = vec![first];
    out.extend(g.detail.iter().map(|d| format!("   {d}")));
    if g.more_detail > 0 {
        out.push(format!("   [… {} more changed lines]", g.more_detail));
    }
    out.push(format!("   e.g. {}", g.example));
    out.push(format!("   {}", place(g)));
    out
}

/// Errors on one line, `4 tests, 2 diffs: message · in file · at place · line N`: `file` is one
/// of their test files, named unless the place is in it.
fn short_entry(n: usize, fold: &Fold, file: Option<&&str>) -> String {
    let g = fold.first;
    let mut entry = format!("{n}. {}", share(g.kind, fold.count));
    if fold.diffs > 1 {
        entry.push_str(&format!(", {} diffs", thousands(fold.diffs)));
    }
    entry.push_str(&format!(": {}", clip_chars(message(g), 100)));
    let placed = |file: &str| g.place.as_ref().and_then(|p| p.strip_prefix(file));
    if let Some(file) = file.filter(|file| !placed(file).is_some_and(|p| p.starts_with(':'))) {
        entry.push_str(&format!(" · in {file}"));
        if fold.files.len() > 1 {
            entry.push_str(&format!(" and {} more", fold.files.len() - 1));
        }
    }
    format!("{entry} · {}", place(g))
}

/// The first and last lines of the text outside the runs, within `chars` characters, saying how
/// many lines lie between them and where.
fn kept(kept: &Kept, chars: usize, reader: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let head_chars = if kept.tail.is_empty() {
        chars
    } else {
        chars / 2
    };
    let mut used = 0;
    for (_, line) in &kept.head {
        used += line.chars().count() + 1;
        if !out.is_empty() && used > head_chars {
            break;
        }
        out.push(line.clone());
    }
    let mut tail: Vec<String> = Vec::new();
    if out.len() == kept.head.len() {
        for (_, line) in kept.tail.iter().rev() {
            used += line.chars().count() + 1;
            if used > chars {
                break;
            }
            tail.push(line.clone());
        }
    }
    let left_out = kept.total - out.len() - tail.len();
    if left_out > 0 {
        let after = kept.head[out.len() - 1].0;
        out.push(format!(
            "[… {} lines left out after line {after} of the full output ({reader}) …]",
            thousands(left_out)
        ));
    }
    out.extend(tail.into_iter().rev());
    while out.last().is_some_and(|l| l.is_empty()) {
        out.pop();
    }
    out
}
