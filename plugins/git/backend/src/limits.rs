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

/// How **End and merge** joins a worktree's branch to the current branch (the setting
/// `worktreeMerge`, wiki: Git plugin › End and merge).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MergeHow {
    /// One commit on the target, the branch's changes and its uncommitted files together.
    Squash,
    /// The branch's commits replayed onto the target in the worktree, then a fast-forward.
    Rebase,
    /// A merge commit with the target and the branch as parents.
    Merge,
}

impl MergeHow {
    pub const ALL: [Self; 3] = [Self::Squash, Self::Rebase, Self::Merge];

    pub fn parse(text: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|how| how.name() == text)
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Squash => "squash",
            Self::Rebase => "rebase",
            Self::Merge => "merge",
        }
    }
}

/// The settings' maximums, as `plugin.json` declares them.
pub const MAX_DIFF_KB: u64 = 2048;
pub const MAX_AGENT_DIFF_KB: u64 = 1024;
pub const MAX_STATUS_FILES: u64 = 10_000;
pub const MAX_BLAME_KB: u64 = 2048;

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
    /// The setting Commit author name (`userName`): the name `commit` uses, ahead of the
    /// repository's own `user.name`; None when empty.
    pub user_name: Option<String>,
    /// The setting Commit author email (`userEmail`), likewise.
    pub user_email: Option<String>,
    /// What the end dialog of **End and merge** preselects (`worktreeMerge`).
    pub worktree_merge: MergeHow,
    /// The most worktrees the branch chip lists (`worktreesListed`).
    pub worktrees_listed: usize,
    /// The patterns of `reviewFold`, as typed (`fold_glob.rs`).
    pub review_fold: Vec<String>,
    /// `reviewFoldRenames`: a rename with no edit is folded in a review.
    pub review_fold_renames: bool,
    /// `reviewFoldLarge`: a file above the diff size limit is folded in a review.
    pub review_fold_large: bool,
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
            user_name: None,
            user_email: None,
            worktree_merge: MergeHow::Squash,
            worktrees_listed: 50,
            review_fold: crate::fold_glob::DEFAULT_PATTERNS.map(str::to_owned).to_vec(),
            review_fold_renames: true,
            review_fold_large: true,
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
        // The maximums are the manifest's: an answer line holds at most 4 MiB.
        if let Some(n) = count("maxDiffKB", 1) {
            self.max_diff_bytes = size(n.min(MAX_DIFF_KB) * 1024);
        }
        if let Some(n) = count("maxAgentDiffKB", 1) {
            self.max_agent_diff_bytes = size(n.min(MAX_AGENT_DIFF_KB) * 1024);
        }
        if let Some(n) = count("maxStatusFiles", 1) {
            self.max_status_files = size(n.min(MAX_STATUS_FILES));
        }
        if let Some(n) = count("maxBlameKB", 1) {
            self.max_blame_bytes = n.min(MAX_BLAME_KB) * 1024;
        }
        if let Some(n) = count("diffContext", 0) {
            self.diff_context = u32::try_from(n.min(100)).unwrap_or(100);
        }
        if let Some(n) = count("branchesListed", 1) {
            self.branches_listed = size(n.min(2000));
        }
        if let Some(n) = count("worktreesListed", 1) {
            self.worktrees_listed = size(n.min(500));
        }
        if let Some(how) = settings["worktreeMerge"].as_str().and_then(MergeHow::parse) {
            self.worktree_merge = how;
        }
        if let Some(n) = count("timeoutReadS", 1) {
            self.timeout_read_ms = u32::try_from(n.min(110) * 1000).unwrap_or(110_000);
        }
        // A list, even an empty one, replaces the held patterns; what is not text in it is dropped.
        if let Some(list) = settings["reviewFold"].as_array() {
            self.review_fold = list.iter().filter_map(Value::as_str).take(crate::fold_glob::MAX_PATTERNS).map(str::to_owned).collect();
        }
        if let Some(on) = settings["reviewFoldRenames"].as_bool() {
            self.review_fold_renames = on;
        }
        if let Some(on) = settings["reviewFoldLarge"].as_bool() {
            self.review_fold_large = on;
        }
        // An empty text clears the identity: the repository's own then applies.
        let identity = |key: &str| settings[key].as_str().map(|text| text.chars().filter(|c| !c.is_control()).collect::<String>().trim().to_owned());
        if let Some(name) = identity("userName") {
            self.user_name = Some(name).filter(|n| !n.is_empty());
        }
        if let Some(email) = identity("userEmail") {
            self.user_email = Some(email).filter(|n| !n.is_empty());
        }
    }
}
