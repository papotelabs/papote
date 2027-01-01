//! Conditions on a block of instructions: whether Papote writes it for this agent, in this
//! setup. Pure: the engine gathers the facts ([`Setup`]) and [`render`] writes the text.
//!
//! **The facts are the setup's, never a message's:** the tools the step offers (the agent's
//! filter, its caller's bound and the conversation's added and removed tools applied; a tool
//! loaded on demand counts as offered), the plugins added to the workspace, and whether the
//! workspace's folder is a Git repository. So the text is the same at each step while the setup
//! is, and the provider's prompt cache keeps its prefix.
//!
//! **Written in Markdown**, as HTML comments a Markdown reader does not show, each alone on its
//! line:
//!
//! ```text
//! <!-- when tool:papote.request_tool -->
//! Text written only when papote__request_tool is offered.
//! <!-- end -->
//! ```
//!
//! - `<!-- when <term> <term>… -->` starts a block; every term must hold. A term is
//!   `tool:<name or glob>` (a tool is offered: `files.write`, `git.*`, as an agent file's
//!   `tools` writes it), `plugin:<id>` (the plugin is added to the workspace) or `git` (the
//!   workspace's folder is a Git repository).
//! - `<!-- end -->` ends it. A block left open runs to the end of the text; a `when` line inside
//!   a block starts the next block (blocks do not nest).
//! - A term Papote does not know counts as holding, so a typo never hides text: the block is
//!   written.
//! - Any other line that is a whole HTML comment (`<!-- … -->`) is a note for whoever edits the
//!   file, never written.
//! - The marker lines are never written, and a blank line left next to another by a block left
//!   out goes with it. A text without markers is written unchanged.
//!
//! The same syntax serves three texts: Papote's own rules ([`render`]), a workspace's
//! `.papote/instructions.md` ([`render_workspace`]: the person's comments kept, an emptied
//! heading left out) and, as a list of terms, a plugin's `instructions` in its manifest, read
//! strictly there ([`crate::plugin::manifest_instructions`]: an unknown term is refused).

use crate::agent_file::tool_glob;
use std::collections::BTreeSet;

/// How a block of `.papote/instructions.md` is written, in one line: what `papote.read_instructions`
/// says above the file, so the Teacher (and whoever reads it) writes blocks right.
pub const WORKSPACE_SYNTAX: &str = "A block between a line `<!-- when <term> <term>… -->` and \
a line `<!-- end -->` is written only for an agent where every term holds: tool:<name or glob> \
(a tool it is offered), plugin:<id> (a plugin added), git (the folder is a Git repository); \
blocks do not nest, and a heading left empty by a block left out is not written.";

/// What opens a comment line.
const OPEN: &str = "<!--";
/// What closes it.
const CLOSE: &str = "-->";

/// One condition on a block of instructions.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Condition {
    /// A tool is offered to the agent: a dotted name or a glob (`files.write`, `git.*`), as an
    /// agent file's `tools` writes it.
    Tool(String),
    /// The plugin of this id is added to the workspace.
    Plugin(String),
    /// The workspace's folder is a Git repository.
    Git,
}

/// The setup the conditions are judged against, gathered once per step from what the step
/// really offers, never from a message.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Setup {
    /// The dotted names of the tools the step offers, those loaded on demand included.
    pub tools: BTreeSet<String>,
    /// The ids of the plugins added to the workspace (none outside any).
    pub plugins: BTreeSet<String>,
    /// The workspace's folder is a Git repository (false outside any, or with no folder).
    pub git: bool,
}

impl Setup {
    /// A setup offering `tools` (dotted names), with no plugin and no Git repository.
    pub fn offering<I, S>(tools: I) -> Self
    where
        I: IntoIterator<Item = S>,
        S: Into<String>,
    {
        Self {
            tools: tools.into_iter().map(Into::into).collect(),
            ..Self::default()
        }
    }

    /// Whether a tool the glob or name `pattern` matches is offered.
    pub fn offers(&self, pattern: &str) -> bool {
        self.tools.iter().any(|name| tool_glob(pattern, name))
    }
}

impl Condition {
    /// The condition a term writes (`tool:files.write`, `plugin:git`, `git`); `None` for a term
    /// that is none of them.
    pub fn parse(term: &str) -> Option<Self> {
        if term == "git" {
            return Some(Self::Git);
        }
        let (kind, value) = term.split_once(':')?;
        if value.is_empty() || value.chars().any(char::is_whitespace) {
            return None;
        }
        match kind {
            "tool" => Some(Self::Tool(value.to_owned())),
            "plugin" => Some(Self::Plugin(value.to_owned())),
            _ => None,
        }
    }

    /// Whether it holds in `setup`.
    pub fn holds(&self, setup: &Setup) -> bool {
        match self {
            Self::Tool(pattern) => setup.offers(pattern),
            Self::Plugin(id) => setup.plugins.contains(id),
            Self::Git => setup.git,
        }
    }
}

/// Whether every one of `conditions` holds in `setup`; none always holds.
pub fn all_hold(conditions: &[Condition], setup: &Setup) -> bool {
    conditions.iter().all(|c| c.holds(setup))
}

/// `text` as written for `setup`: each block whose conditions do not all hold left out, the
/// marker and comment lines taken away (see the module).
pub fn render(text: &str, setup: &Setup) -> String {
    render_with(text, setup, &|_| None)
}

/// [`render`], `other` answering the terms no [`Condition`] writes (`Some(holds)`) before they
/// count as unknown (`None`, holding): the permissions text's `level:` terms
/// ([`crate::permission_text`]).
pub fn render_with(text: &str, setup: &Setup, other: &dyn Fn(&str) -> Option<bool>) -> String {
    let holds = |term: &str| match Condition::parse(term) {
        Some(condition) => condition.holds(setup),
        None => other(term).unwrap_or(true),
    };
    join(&pieces(text, &holds, false))
}

/// A workspace's `.papote/instructions.md` as written for `setup`: as [`render`], with two
/// differences, since the person writes this file and its comments are theirs.
///
/// - Only the `when` and `end` markers are taken away: any other comment line is written, as
///   it was before conditions (a person's comment never starts to vanish).
/// - A heading (`#` to `######`, outside a code fence) whose section is left with nothing
///   written because of a block left out goes too, so no empty heading is sent.
///
/// A text with no `when` or `end` line is returned unchanged, byte for byte.
pub fn render_workspace(text: &str, setup: &Setup) -> String {
    let markers = text.split('\n').any(|line| {
        matches!(
            marker(line.trim()),
            Some(Marker::When(_)) | Some(Marker::End)
        )
    });
    if !markers {
        return text.to_owned();
    }
    let holds = |term: &str| Condition::parse(term).is_none_or(|c| c.holds(setup));
    let mut out = pieces(text, &holds, true);
    drop_emptied_headings(&mut out);
    join(&collapse_blanks(out))
}

/// What is wrong with the blocks of `text`, one line each, in the order found: a `when` line
/// inside a block (blocks do not nest, so it ends the one before), an `end` with no block
/// open, a block left open at the end. Empty when every block is closed. A lesson may not add
/// to them ([`crate::learn::lesson::check_result`]).
pub fn block_faults(text: &str) -> Vec<String> {
    let mut faults = Vec::new();
    let mut open: Option<usize> = None;
    for (n, line) in text.split('\n').enumerate() {
        match marker(line.trim()) {
            Some(Marker::When(_)) => {
                if let Some(at) = open {
                    faults.push(format!(
                        "line {}: a `when` line inside the block of line {}, which has no `<!-- end -->`",
                        n + 1,
                        at + 1
                    ));
                }
                open = Some(n);
            }
            Some(Marker::End) if open.is_none() => {
                faults.push(format!(
                    "line {}: an `<!-- end -->` with no block open",
                    n + 1
                ));
            }
            Some(Marker::End) => open = None,
            _ => {}
        }
    }
    if let Some(at) = open {
        faults.push(format!(
            "line {}: a block with no `<!-- end -->`, running to the end of the file",
            at + 1
        ));
    }
    faults
}

/// Whether `text` ends inside a block: a `when` line with no `end` after it. What is added at
/// the end of such a text would be written only where that block's terms hold.
pub fn ends_in_block(text: &str) -> bool {
    let mut open = false;
    for line in text.split('\n') {
        match marker(line.trim()) {
            Some(Marker::When(_)) => open = true,
            Some(Marker::End) => open = false,
            _ => {}
        }
    }
    open
}

/// One line of a text as written, or the place of lines left out.
enum Piece<'a> {
    /// A line written.
    Line(&'a str),
    /// One or more lines left out (a marker, a note, a block whose terms do not all hold).
    Cut,
}

/// `text`'s lines as written where `holds` answers each term of a `when` line, the places of
/// those left out marked. A blank line right after a cut, following a blank line (or at the
/// start), goes: a block left out takes its blank line with it. `keep_notes`: a comment line
/// that is no marker is written rather than left out.
fn pieces<'a>(text: &'a str, holds: &dyn Fn(&str) -> bool, keep_notes: bool) -> Vec<Piece<'a>> {
    let mut out: Vec<Piece<'a>> = Vec::new();
    let mut writing = true;
    for line in text.split('\n') {
        let trimmed = line.trim();
        match marker(trimmed) {
            Some(Marker::When(terms)) => {
                writing = terms.split_whitespace().all(holds);
                out.push(Piece::Cut);
                continue;
            }
            Some(Marker::End) => {
                writing = true;
                out.push(Piece::Cut);
                continue;
            }
            Some(Marker::Note) if !keep_notes => {
                out.push(Piece::Cut);
                continue;
            }
            _ => {}
        }
        out.push(if writing {
            Piece::Line(line)
        } else {
            Piece::Cut
        });
    }
    collapse_blanks(out)
}

/// `pieces` with each blank line that follows a cut and a blank line (or the start) taken
/// away, and the cuts merged.
fn collapse_blanks(pieces: Vec<Piece<'_>>) -> Vec<Piece<'_>> {
    let mut out: Vec<Piece<'_>> = Vec::new();
    let mut cut = false;
    for piece in pieces {
        match piece {
            Piece::Cut => {
                if !cut {
                    out.push(Piece::Cut);
                }
                cut = true;
            }
            Piece::Line(line) => {
                let after_blank = out
                    .iter()
                    .rev()
                    .find_map(|p| match p {
                        Piece::Line(l) => Some(l.trim().is_empty()),
                        Piece::Cut => None,
                    })
                    .unwrap_or(true);
                if line.trim().is_empty() && cut && after_blank {
                    continue;
                }
                out.push(Piece::Line(line));
                cut = false;
            }
        }
    }
    out
}

/// Turns into a cut each heading whose section (down to the next heading of its level or
/// above) holds a cut and no line written but blank ones: what was under it was all left out.
/// From the last heading up, so a section emptied of its emptied subsections goes too.
fn drop_emptied_headings(pieces: &mut [Piece<'_>]) {
    let mut fence = false;
    let levels: Vec<Option<usize>> = pieces
        .iter()
        .map(|p| match p {
            Piece::Line(line) => {
                let t = line.trim_start();
                if t.starts_with("```") || t.starts_with("~~~") {
                    fence = !fence;
                    return None;
                }
                if fence { None } else { heading_level(t) }
            }
            Piece::Cut => None,
        })
        .collect();
    for i in (0..pieces.len()).rev() {
        let Some(level) = levels[i] else {
            continue;
        };
        let (mut written, mut cut) = (false, false);
        for (j, piece) in pieces.iter().enumerate().skip(i + 1) {
            match piece {
                Piece::Cut => cut = true,
                Piece::Line(_) if levels[j].is_some_and(|l| l <= level) => break,
                Piece::Line(line) => written |= !line.trim().is_empty(),
            }
        }
        if cut && !written {
            pieces[i] = Piece::Cut;
        }
    }
}

/// The level of a Markdown heading line (`## Title` is 2), its leading spaces taken away.
fn heading_level(line: &str) -> Option<usize> {
    let level = line.chars().take_while(|&c| c == '#').count();
    let rest = &line[level..];
    ((1..=6).contains(&level) && (rest.is_empty() || rest.starts_with([' ', '\t', '\r'])))
        .then_some(level)
}

/// The lines written, joined.
fn join(pieces: &[Piece<'_>]) -> String {
    let lines: Vec<&str> = pieces
        .iter()
        .filter_map(|p| match p {
            Piece::Line(line) => Some(*line),
            Piece::Cut => None,
        })
        .collect();
    lines.join("\n")
}

/// A marker line, read.
enum Marker<'a> {
    /// `<!-- when … -->`, with its terms.
    When(&'a str),
    /// `<!-- end -->`.
    End,
    /// Any other comment line: a note for whoever edits the file.
    Note,
}

/// The marker `line` (trimmed) is, when it is a whole HTML comment.
fn marker(line: &str) -> Option<Marker<'_>> {
    let inner = line.strip_prefix(OPEN)?.strip_suffix(CLOSE)?.trim();
    if inner == "end" {
        return Some(Marker::End);
    }
    match inner.strip_prefix("when") {
        Some(terms) if terms.is_empty() || terms.starts_with(char::is_whitespace) => {
            Some(Marker::When(terms.trim()))
        }
        _ => Some(Marker::Note),
    }
}

#[cfg(test)]
#[path = "conditions_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "conditions_workspace_tests.rs"]
mod workspace_tests;
