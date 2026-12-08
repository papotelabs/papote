//! An agent's tools (wiki: Agent protocol › Tools of an agent): names written `<plugin>.<tool>`
//! with `*` globs, Claude Code's names mapped on reading, a denylist that wins over the
//! allowlist, and the core's `ask`, `confirm` and `notify` always present.

/// The core's tools every agent has, whatever its lists say.
pub const ALWAYS_PRESENT: &[&str] = &["papote.ask", "papote.confirm", "papote.notify"];

/// Claude Code's tool names and the Papote tool each maps to.
const CLAUDE_CODE: &[(&str, &str)] = &[
    ("Read", "files.read"),
    ("Grep", "files.search"),
    ("Glob", "files.search"),
    ("Edit", "files.edit"),
    ("MultiEdit", "files.edit"),
    ("Write", "files.write"),
    ("Bash", "papote.run_trimmed"),
];

/// A name of an agent file's `tools` or `disallowedTools`, as read.
pub(super) enum ToolName {
    /// A Papote name or glob (`git.*`, `files.read`), or a Claude Code name mapped to one.
    Papote(String),
    /// A name with no equivalent (`NotebookEdit`, `mcp__x__y`): ignored with a warning.
    Unmapped,
}

/// Maps one name: Claude Code's by [`CLAUDE_CODE`], else a dotted Papote name of lowercase
/// letters, digits, `-`, `_` and `*`.
pub(super) fn map_tool(name: &str) -> ToolName {
    if let Some((_, papote)) = CLAUDE_CODE.iter().find(|(cc, _)| *cc == name) {
        return ToolName::Papote((*papote).to_owned());
    }
    let part_ok = |p: &str| {
        !p.is_empty()
            && p.chars().all(|c| {
                c.is_ascii_lowercase() || c.is_ascii_digit() || matches!(c, '-' | '_' | '*')
            })
    };
    match name.split_once('.') {
        Some((plugin, tool)) if part_ok(plugin) && part_ok(tool) => {
            ToolName::Papote(name.to_owned())
        }
        _ => ToolName::Unmapped,
    }
}

/// Which tools an agent may be offered and call.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ToolFilter {
    allow: Option<Vec<String>>,
    deny: Vec<String>,
    /// The caller's filter, for a nested run: a tool must pass it too.
    outer: Option<Box<ToolFilter>>,
}

impl ToolFilter {
    /// `allow` absent: every tool; `deny` wins over it.
    pub fn new(allow: Option<Vec<String>>, deny: Vec<String>) -> Self {
        Self {
            allow,
            deny,
            outer: None,
        }
    }

    /// This filter bounded by `outer` (a nested run's by its caller's): a tool passes only
    /// when both allow it, so a call never widens what an agent may do.
    pub fn within(mut self, outer: ToolFilter) -> Self {
        self.outer = Some(Box::new(match self.outer.take() {
            Some(mine) => mine.within(outer),
            None => outer,
        }));
        self
    }

    /// Only the [`ALWAYS_PRESENT`] tools: what a conversation gets whose agent is no longer
    /// loaded, so a missing file never widens what it may do.
    pub fn always_present_only() -> Self {
        Self::new(Some(Vec::new()), Vec::new())
    }

    /// Whether the tool of dotted name `name` (`git.push`, `papote.ask`) is allowed.
    pub fn allows(&self, name: &str) -> bool {
        if ALWAYS_PRESENT.contains(&name) {
            return true;
        }
        if self.outer.as_ref().is_some_and(|o| !o.allows(name)) {
            return false;
        }
        if self.deny.iter().any(|p| glob(p, name)) {
            return false;
        }
        match &self.allow {
            None => true,
            Some(allow) => allow.iter().any(|p| glob(p, name)),
        }
    }

    /// Whether the tool of dotted name `name` is on a denylist: this filter's, or its caller's
    /// for a nested run. A tool that follows another ([`crate::tools::offered_to`]) is never
    /// offered when denied by name.
    pub fn denies(&self, name: &str) -> bool {
        if ALWAYS_PRESENT.contains(&name) {
            return false;
        }
        self.deny.iter().any(|p| glob(p, name))
            || self.outer.as_ref().is_some_and(|o| o.denies(name))
    }
}

/// Whether `name` matches `pattern`, where `*` stands for any run of characters.
fn glob(pattern: &str, name: &str) -> bool {
    let mut parts = pattern.split('*');
    let Some(first) = parts.next() else {
        return false;
    };
    let Some(mut rest) = name.strip_prefix(first) else {
        return false;
    };
    let parts: Vec<&str> = parts.collect();
    let Some((last, middle)) = parts.split_last() else {
        // No `*`: the whole name.
        return rest.is_empty();
    };
    for part in middle {
        match rest.find(part) {
            Some(at) => rest = &rest[at + part.len()..],
            None => return false,
        }
    }
    rest.ends_with(last)
}

#[cfg(test)]
mod tests {
    use super::glob;

    #[test]
    fn globs() {
        assert!(glob("git.*", "git.push"));
        assert!(glob("git.push", "git.push"));
        assert!(!glob("git.push", "git.push_tags"));
        assert!(glob("*.read", "files.read"));
        assert!(glob("files.*e*", "files.search"));
        assert!(!glob("git.*", "github.pr"));
        assert!(!glob("a*b*c", "abx"));
    }

    #[test]
    fn within_never_widens() {
        use super::ToolFilter;
        let caller = ToolFilter::new(Some(vec!["files.*".into(), "papote.*".into()]), Vec::new());
        let called = ToolFilter::new(None, vec!["files.write".into()]).within(caller);
        assert!(called.allows("files.read"));
        assert!(!called.allows("files.write"), "its own denylist");
        assert!(!called.allows("git.push"), "its caller has none");
        assert!(called.allows("papote.ask"), "always present");
        let deeper = ToolFilter::default().within(called);
        assert!(!deeper.allows("files.write") && !deeper.allows("git.push"));
    }
}
