//! The settings G1 reads (wiki: Git plugin › Settings), from `_meta["papote/settings"]`, the
//! notification `papote/settings.changed` or `papote:plugin/settings`. A key missing or not of
//! its type keeps the value held (Papote checked it against the schema); before any value has
//! come, the manifest's defaults apply, and a test keeps the two equal.

use serde_json::Value;

/// How a diff or a blame treats whitespace: the four values.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Whitespace {
    All,
    IgnoreChange,
    IgnoreAll,
    IgnoreCrAtEol,
}

impl Whitespace {
    pub fn parse(text: &str) -> Option<Self> {
        match text {
            "all" => Some(Self::All),
            "ignore-change" => Some(Self::IgnoreChange),
            "ignore-all" => Some(Self::IgnoreAll),
            "ignore-cr-at-eol" => Some(Self::IgnoreCrAtEol),
            _ => None,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::All => "all",
            Self::IgnoreChange => "ignore-change",
            Self::IgnoreAll => "ignore-all",
            Self::IgnoreCrAtEol => "ignore-cr-at-eol",
        }
    }

    /// The option of `git diff` and `git blame`, none for `all`.
    pub fn diff_flag(self) -> Option<&'static str> {
        match self {
            Self::All => None,
            Self::IgnoreChange => Some("--ignore-space-change"),
            Self::IgnoreAll => Some("--ignore-all-space"),
            Self::IgnoreCrAtEol => Some("--ignore-cr-at-eol"),
        }
    }

    /// `git blame` knows only `-w`: the two `ignore` values that drop whitespace take it.
    pub fn blame_flag(self) -> Option<&'static str> {
        match self {
            Self::IgnoreChange | Self::IgnoreAll => Some("-w"),
            Self::All | Self::IgnoreCrAtEol => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Limits {
    pub commits_listed: usize,
    pub whitespace: Whitespace,
    pub max_diff_bytes: usize,
    pub max_agent_diff_bytes: usize,
    pub max_status_files: usize,
    pub max_blame_bytes: u64,
    pub diff_context: u32,
    pub timeout_read_ms: u32,
    /// The most local branches, and the most remote branches, the branch switcher lists.
    pub branches_listed: usize,
}

impl Default for Limits {
    fn default() -> Self {
        Self {
            commits_listed: 50,
            whitespace: Whitespace::All,
            max_diff_bytes: 512 * 1024,
            max_agent_diff_bytes: 64 * 1024,
            max_status_files: 5000,
            max_blame_bytes: 1024 * 1024,
            diff_context: 3,
            timeout_read_ms: 15_000,
            branches_listed: 200,
        }
    }
}

impl Limits {
    /// Takes what `settings` holds over the values held.
    pub fn apply(&mut self, settings: &Value) {
        let count = |key: &str, least: u64| settings[key].as_u64().filter(|n| *n >= least);
        let size = |n: u64| usize::try_from(n).unwrap_or(usize::MAX);
        if let Some(n) = count("commitsListed", 1) {
            self.commits_listed = size(n.min(500));
        }
        if let Some(ws) = settings["whitespace"].as_str().and_then(Whitespace::parse) {
            self.whitespace = ws;
        }
        if let Some(n) = count("maxDiffKB", 1) {
            self.max_diff_bytes = size(n.saturating_mul(1024));
        }
        if let Some(n) = count("maxAgentDiffKB", 1) {
            self.max_agent_diff_bytes = size(n.saturating_mul(1024));
        }
        if let Some(n) = count("maxStatusFiles", 1) {
            self.max_status_files = size(n);
        }
        if let Some(n) = count("maxBlameKB", 1) {
            self.max_blame_bytes = n.saturating_mul(1024);
        }
        if let Some(n) = count("diffContext", 0) {
            self.diff_context = u32::try_from(n.min(100)).unwrap_or(100);
        }
        if let Some(n) = count("branchesListed", 1) {
            self.branches_listed = size(n.min(2000));
        }
        if let Some(n) = count("timeoutReadS", 1) {
            self.timeout_read_ms = u32::try_from(n.min(110) * 1000).unwrap_or(110_000);
        }
    }
}
