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
    /// Tools the conversation added to this layer (exact dotted names): allowed here even
    /// when `allow` lacks them or `deny` names them, since the denylist only trims the list a
    /// conversation starts with (wiki: Agent protocol › Tools of a conversation).
    added: Vec<String>,
    /// Tools the person removed from the conversation (exact dotted names): refused here
    /// whatever the lists say, `ask`, `confirm` and `notify` aside.
    removed: Vec<String>,
    /// The filter of an unattended run ([`ToolFilter::unattended`]): the tools withheld from
    /// it are refused before anything else is read, `ask`, `confirm` and `notify` included.
    unattended: bool,
}

impl ToolFilter {
    /// `allow` absent: every tool; `deny` wins over it.
    pub fn new(allow: Option<Vec<String>>, deny: Vec<String>) -> Self {
        Self {
            allow,
            deny,
            outer: None,
            added: Vec::new(),
            removed: Vec::new(),
            unattended: false,
        }
    }

    /// This filter for an unattended run: what [`crate::automation::unattended::WITHHELD_TOOLS`]
    /// names is never allowed, whatever the file, the conversation or the always-present rule
    /// say (wiki: Automated notes › Unattended runs).
    pub fn unattended(mut self) -> Self {
        self.unattended = true;
        self
    }

    /// This layer with a conversation's live changes put on it: `added` pass it, `removed`
    /// do not. Replaces the changes it had; the outer layers keep theirs.
    pub fn with_changes(mut self, added: Vec<String>, removed: Vec<String>) -> Self {
        self.added = added;
        self.removed = removed;
        self
    }

    /// Whether this layer names `name` itself (added by the conversation, or written out, not
    /// through a glob, in the file's `tools`), and so does every layer it is bounded by: a
    /// nested run's caller, the agents a turn was handed over from. A tool offered only by
    /// name ([`crate::tools::offered_to`]) needs it, so a called agent whose file names such a
    /// tool has it only when its caller has it too.
    pub fn names(&self, name: &str) -> bool {
        let own = self.added.iter().any(|a| a == name)
            || self
                .allow
                .as_ref()
                .is_some_and(|allow| allow.iter().any(|a| a == name));
        own && self.outer.as_ref().is_none_or(|o| o.names(name))
    }

    /// Whether the file's own lists (not the conversation's changes, not the caller's) let
    /// `name` through: what "From the agent's file" means in a conversation's tools.
    pub fn file_allows(&self, name: &str) -> bool {
        !self.deny.iter().any(|p| glob(p, name))
            && match &self.allow {
                None => true,
                Some(allow) => allow.iter().any(|p| glob(p, name)),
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

    /// This filter's layers, itself first then each layer it is bounded by, as tool lists to
    /// record ([`crate::tool_bound`]): a tool the person removed is refused by its layer; one
    /// a conversation added is not kept (it passed for that conversation, not for another), so
    /// the layers never let through more than the filter does.
    pub fn bound_layers(&self) -> Vec<crate::tool_bound::BoundTools> {
        let mut out = Vec::new();
        let mut layer = Some(self);
        while let Some(f) = layer {
            let mut disallowed = f.deny.clone();
            disallowed.extend(f.removed.iter().cloned());
            out.push(crate::tool_bound::BoundTools {
                tools: f.allow.clone(),
                disallowed_tools: disallowed,
            });
            layer = f.outer.as_deref();
        }
        out
    }

    /// Only the [`ALWAYS_PRESENT`] tools: what a conversation gets whose agent is no longer
    /// loaded, so a missing file never widens what it may do. It denies
    /// `papote.request_tool`, which [`crate::tools::offered_to`] otherwise offers to any list:
    /// only the person adds a tool to such a conversation.
    pub fn always_present_only() -> Self {
        Self::new(
            Some(Vec::new()),
            vec![crate::request_tool::REQUEST_TOOL.to_owned()],
        )
    }

    /// Whether this is an unattended run's filter and `name` is withheld from it: refused
    /// whatever else says, even by the rules that offer a tool its lists do not allow
    /// ([`crate::tools::offered_to`]).
    pub fn withholds(&self, name: &str) -> bool {
        self.unattended && crate::automation::unattended::withheld(name)
    }

    /// Whether the tool of dotted name `name` (`git.push`, `papote.ask`) is allowed.
    pub fn allows(&self, name: &str) -> bool {
        if self.withholds(name) {
            return false;
        }
        if ALWAYS_PRESENT.contains(&name) {
            return true;
        }
        if self.outer.as_ref().is_some_and(|o| !o.allows(name)) {
            return false;
        }
        if self.removed.iter().any(|r| r == name) {
            return false;
        }
        self.added.iter().any(|a| a == name) || self.file_allows(name)
    }

    /// Whether the tool of dotted name `name` is on a denylist: this filter's, or its caller's
    /// for a nested run. A tool that follows another ([`crate::tools::offered_to`]) is never
    /// offered when denied by name.
    pub fn denies(&self, name: &str) -> bool {
        if ALWAYS_PRESENT.contains(&name) {
            return false;
        }
        let own = self.removed.iter().any(|r| r == name)
            || (self.deny.iter().any(|p| glob(p, name)) && !self.added.iter().any(|a| a == name));
        own || self.outer.as_ref().is_some_and(|o| o.denies(name))
    }
}

/// Whether `name` matches `pattern`, where `*` stands for any run of characters.
pub(crate) fn glob(pattern: &str, name: &str) -> bool {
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

    #[test]
    fn an_unattended_run_is_refused_the_withheld_tools_whatever_else_says() {
        use super::ToolFilter;
        let added = vec!["papote.call_agent".to_owned()];
        let filter = ToolFilter::new(None, Vec::new())
            .with_changes(added, Vec::new())
            .unattended();
        for withheld in ["papote.ask", "papote.notify", "papote.call_agent"] {
            assert!(!filter.allows(withheld), "{withheld}");
        }
        assert!(filter.allows("papote.rename") && filter.allows("files.read"));
        // An agent file that allows nothing still runs, with no tools.
        let none = ToolFilter::always_present_only().unattended();
        assert!(!none.allows("papote.ask") && !none.allows("files.read"));
    }

    #[test]
    fn live_changes_add_past_the_denylist_and_remove_past_the_allowlist() {
        use super::ToolFilter;
        let file = ToolFilter::new(Some(vec!["files.*".into()]), vec!["files.write".into()]);
        let live = file.clone().with_changes(
            vec!["files.write".into(), "papote.read_conversation".into()],
            vec!["files.read".into(), "papote.ask".into()],
        );
        assert!(
            live.allows("files.write"),
            "the denylist only trims the start"
        );
        assert!(!live.denies("files.write"));
        assert!(live.allows("papote.read_conversation") && live.names("papote.read_conversation"));
        assert!(!live.allows("files.read") && live.denies("files.read"));
        assert!(live.allows("papote.ask"), "always present");
        assert!(!file.names("files.search") && file.allows("files.search"));
        let caller = ToolFilter::new(Some(vec!["files.read".into()]), Vec::new());
        let bounded = live.within(caller);
        assert!(!bounded.allows("files.write"), "never past the caller");
    }

    #[test]
    fn a_layer_names_a_tool_only_when_every_layer_around_it_does() {
        use super::ToolFilter;
        let named = || ToolFilter::new(Some(vec!["papote.send_message".into()]), Vec::new());
        // A caller with every tool allows it, but does not name it: it is not offered it.
        let under_any = named().within(ToolFilter::default());
        assert!(under_any.allows("papote.send_message"));
        assert!(!under_any.names("papote.send_message"));
        let under_glob = named().within(ToolFilter::new(Some(vec!["papote.*".into()]), Vec::new()));
        assert!(!under_glob.names("papote.send_message"));
        assert!(named().within(named()).names("papote.send_message"));
        // Added by the conversation, a layer names it as its file would.
        let added =
            ToolFilter::default().with_changes(vec!["papote.send_message".into()], Vec::new());
        assert!(named().within(added).names("papote.send_message"));
    }
}
