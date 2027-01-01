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

use crate::agent_file::tool_glob;
use std::collections::BTreeSet;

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
    let mut out: Vec<&str> = Vec::new();
    let mut writing = true;
    // A line was left out since the last one written: a blank line meeting another goes.
    let mut cut = false;
    for line in text.split('\n') {
        let trimmed = line.trim();
        if let Some(marker) = marker(trimmed) {
            match marker {
                Marker::When(terms) => writing = terms.split_whitespace().all(&holds),
                Marker::End => writing = true,
                Marker::Note => {}
            }
            cut = true;
            continue;
        }
        if !writing {
            cut = true;
            continue;
        }
        let after_blank = out.last().is_none_or(|l| l.trim().is_empty());
        if trimmed.is_empty() && cut && after_blank {
            continue;
        }
        out.push(line);
        cut = false;
    }
    out.join("\n")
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
