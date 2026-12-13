//! What the model reads of a command's output (wiki: Token savings › 1. Output compaction of
//! commands, 3. Safety rules): the bundled `rtk` compacts it when it has a filter for the
//! program, its markers of "not compacted" are detected, and anything over the size cap is cut
//! to head and tail. The first line always says which happened, the real exit code, the line
//! counts the core made itself, and the output id. Pure.

use super::CommandLimits;

/// The `rtk pipe` filter for a command, from its program and first argument; `None` when `rtk`
/// has none (the output is then shown not compacted). Only `rtk pipe`'s own filter names.
pub fn rtk_filter(argv: &[String]) -> Option<&'static str> {
    let program = argv.first().map(|p| stem(p))?;
    if let Some(same) = SAME_NAME.iter().find(|n| **n == program) {
        return Some(same);
    }
    let sub = argv.get(1).map(String::as_str).unwrap_or_default();
    Some(match (program.as_str(), sub) {
        ("cargo", "test" | "nextest") => "cargo-test",
        ("go", "test") => "go-test",
        ("go", "build" | "vet") => "go-build",
        ("git", "log") => "git-log",
        ("git", "diff") => "git-diff",
        ("git", "status") => "git-status",
        ("ruff", "check") => "ruff-check",
        ("ruff", "format") => "ruff-format",
        ("pytest" | "py.test", _) => "pytest",
        ("python" | "python3", "-m") if argv.get(2).is_some_and(|m| m == "pytest") => "pytest",
        ("vitest", _) => "vitest",
        ("pnpm" | "npx" | "npm", "vitest") => "vitest",
        ("pnpm" | "npx", "tsc") | ("tsc", _) => "tsc",
        _ => return None,
    })
}

/// The `rtk pipe` filters named like their program.
const SAME_NAME: [&str; 13] = [
    "ctest", "grep", "rg", "find", "fd", "mypy", "prettier", "phpunit", "pest", "paratest",
    "phpstan", "ecs", "pint",
];

/// A program's name without folder, extension or case (`Cargo.exe` → `cargo`).
fn stem(program: &str) -> String {
    let file = program.rsplit(['/', '\\']).next().unwrap_or(program);
    let stem = match file.rsplit_once('.') {
        Some((s, ext)) if !s.is_empty() && ext.eq_ignore_ascii_case("exe") => s,
        _ => file,
    };
    stem.to_ascii_lowercase()
}

/// What `rtk` prints when it passes output through or cannot read it (*proposed* list): such a
/// result is shown not compacted, never as a pass.
pub const NOT_COMPACTED_MARKERS: [(&str, &str); 4] = [
    ("[RTK:PASSTHROUGH]", "rtk passed it through"),
    ("parsing tiers failed", "rtk could not parse it"),
    ("program not found", "rtk could not read it"),
    ("Unknown filter", "rtk has no such filter"),
];

/// How the output reached the model.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Shown {
    /// `rtk`'s text, which the core judged a real compaction.
    Compacted(String),
    /// The raw output, and why it was not compacted.
    Raw(String),
}

/// Judges what `rtk` gave for `raw`: a marker, nothing at all, or no fewer lines than the raw
/// text all mean "not compacted" (rule 2: a passthrough is never a pass).
pub fn judge(program: &str, raw: &str, compacted: &str) -> Shown {
    let program = stem(program);
    if let Some((_, why)) = NOT_COMPACTED_MARKERS
        .iter()
        .find(|(marker, _)| compacted.contains(marker))
    {
        return Shown::Raw(format!("{why} for \"{program}\""));
    }
    if compacted.trim().is_empty() && !raw.trim().is_empty() {
        return Shown::Raw(format!("rtk printed nothing for \"{program}\""));
    }
    if line_count(compacted) >= line_count(raw) {
        return Shown::Raw(format!("rtk left it whole for \"{program}\""));
    }
    Shown::Compacted(compacted.to_owned())
}

/// Lines of `text`, as the core counts them (not `rtk`'s figures).
pub fn line_count(text: &str) -> usize {
    text.lines().count()
}

/// `1234567` → `1,234,567`.
pub fn thousands(n: usize) -> String {
    let digits = n.to_string();
    let mut out = String::new();
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(c);
    }
    out
}

/// `exit code 1`, or `no exit code` when the OS gave none.
pub fn exit_words(code: Option<i32>) -> String {
    match code {
        Some(c) => format!("exit code {c}"),
        None => "no exit code".to_owned(),
    }
}

/// Which lines a cut result's text holds, for its "read the rest" pointer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Numbering {
    /// The saved output itself: its line numbers are those `papote.read_output` reads.
    Saved,
    /// `rtk`'s compacted text: its lines are not the saved output's, so no line is named.
    Compacted,
}

/// Cuts `text` to its first and last lines when it is over the cap (lines or characters),
/// saying how many lines were left out and how to read them. Unchanged when it fits.
pub fn cut(text: &str, output: &str, limits: &CommandLimits, numbering: Numbering) -> String {
    let lines: Vec<&str> = text.lines().collect();
    let fits = lines.len() <= limits.result_lines && text.chars().count() <= limits.result_chars;
    if fits {
        return text.to_owned();
    }
    let head = limits.head_lines.min(lines.len());
    let tail = limits
        .result_lines
        .saturating_sub(head)
        .min(lines.len() - head);
    let mut kept: Vec<String> = lines[..head].iter().map(|l| clip(l, limits)).collect();
    let left_out = lines.len() - head - tail;
    if left_out > 0 {
        kept.push(match numbering {
            Numbering::Saved => format!(
                "[… {} lines left out: papote.read_output {output} from line {} …]",
                thousands(left_out),
                head + 1
            ),
            Numbering::Compacted => format!(
                "[… {} lines left out: papote.read_output {output} reads the full output …]",
                thousands(left_out)
            ),
        });
    }
    kept.extend(lines[lines.len() - tail..].iter().map(|l| clip(l, limits)));
    kept.join("\n")
}

/// One line cut to the per-line share of the character cap.
fn clip(line: &str, limits: &CommandLimits) -> String {
    clip_chars(
        line,
        (limits.result_chars / limits.result_lines.max(1)).max(200),
    )
}

/// `line` cut to its first `most` characters, with a marker when it was longer: one line of a
/// result (a minified bundle, a progress bar without newlines) must not pass the result's cap.
pub(crate) fn clip_chars(line: &str, most: usize) -> String {
    match line.char_indices().nth(most) {
        Some((at, _)) => format!("{}[… line cut]", &line[..at]),
        None => line.to_owned(),
    }
}

/// The result's first line.
pub fn first_line(shown: &Shown, raw: &str, exit_code: Option<i32>, output: &str) -> String {
    let full = line_count(raw);
    match shown {
        Shown::Compacted(text) => {
            let sent = line_count(text);
            format!(
                "[compacted: {} → {} lines, {} left out · {} · output {output}]",
                thousands(full),
                thousands(sent),
                thousands(full.saturating_sub(sent)),
                exit_words(exit_code)
            )
        }
        Shown::Raw(why) => format!(
            "[not compacted: {why} · {} · {} lines · output {output}]",
            exit_words(exit_code),
            thousands(full)
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn argv(words: &[&str]) -> Vec<String> {
        words.iter().map(|w| (*w).to_owned()).collect()
    }

    #[test]
    fn filters_follow_the_program_and_its_first_argument() {
        assert_eq!(rtk_filter(&argv(&["cargo", "test"])), Some("cargo-test"));
        assert_eq!(
            rtk_filter(&argv(&["Cargo.exe", "test"])),
            Some("cargo-test")
        );
        assert_eq!(rtk_filter(&argv(&["cargo", "build"])), None);
        assert_eq!(
            rtk_filter(&argv(&["python", "-m", "pytest"])),
            Some("pytest")
        );
        assert_eq!(rtk_filter(&argv(&["rg", "x"])), Some("rg"));
        assert_eq!(rtk_filter(&argv(&["make"])), None);
        assert_eq!(rtk_filter(&[]), None);
    }

    #[test]
    fn a_marker_or_no_gain_is_not_a_compaction() {
        let raw = "a\nb\nc\n";
        assert_eq!(
            judge("make", raw, "[RTK:PASSTHROUGH]\na\nb\nc"),
            Shown::Raw("rtk passed it through for \"make\"".into())
        );
        assert_eq!(
            judge("cargo", raw, ""),
            Shown::Raw("rtk printed nothing for \"cargo\"".into())
        );
        assert_eq!(
            judge("cargo", raw, "a\nb\nc"),
            Shown::Raw("rtk left it whole for \"cargo\"".into())
        );
        assert_eq!(judge("cargo", raw, "c"), Shown::Compacted("c".into()));
    }

    #[test]
    fn the_first_line_counts_lines_itself() {
        let raw = "x\n".repeat(212);
        let shown = Shown::Compacted("y\n".repeat(18));
        assert_eq!(
            first_line(&shown, &raw, Some(1), "out_12"),
            "[compacted: 212 → 18 lines, 194 left out · exit code 1 · output out_12]"
        );
        let raw = "x\n".repeat(3040);
        let shown = Shown::Raw("rtk passed it through for \"make\"".into());
        assert_eq!(
            first_line(&shown, &raw, Some(0), "out_13"),
            "[not compacted: rtk passed it through for \"make\" · exit code 0 · 3,040 lines · \
             output out_13]"
        );
        assert_eq!(thousands(1_234_567), "1,234,567");
        assert_eq!(exit_words(None), "no exit code");
    }

    #[test]
    fn a_long_output_keeps_head_and_tail() {
        let limits = CommandLimits {
            result_lines: 10,
            head_lines: 3,
            ..CommandLimits::default()
        };
        let text = (1..=100)
            .map(|n| n.to_string())
            .collect::<Vec<_>>()
            .join("\n");
        let out = cut(&text, "out_1", &limits, Numbering::Saved);
        let lines: Vec<&str> = out.lines().collect();
        assert_eq!(lines.len(), 11);
        assert_eq!(&lines[..3], ["1", "2", "3"]);
        assert_eq!(
            lines[3],
            "[… 90 lines left out: papote.read_output out_1 from line 4 …]"
        );
        assert_eq!(lines[10], "100");
        assert_eq!(cut("short", "out_1", &limits, Numbering::Saved), "short");
        // rtk's text is numbered otherwise than the saved output: no line is named.
        let out = cut(&text, "out_1", &limits, Numbering::Compacted);
        assert_eq!(
            out.lines().nth(3),
            Some("[… 90 lines left out: papote.read_output out_1 reads the full output …]")
        );
    }
}
