//! The scanner of `plugin_names_md.rs`: where a Markdown text names a shipped plugin, from its
//! text alone (no regex: the guards' crate has none). HTML comments are read like the rest: the
//! conditional blocks of the core's prompts live in them. A case is on one line.
//!
//! Three kinds of case (a bare word such as "files", "git" or "browser" is prose, never a case):
//!
//! - (a) a tool or a slot: the id, then `.` or `__`, then a name that starts with a letter
//!   (`git.push`, `files.tree-row`, `dashboard__add_panel`). Nothing that continues a word, a path
//!   or a dotted name may precede the id: no letter, digit, `_`, `.`, `/`, `\`, `-` or `:`
//!   (`myfiles.x`, `foo.git.bar`, `https://claude.ai`, `tool:files.write` is (b)'s). A sentence's
//!   full stop ("the git. Then") is no case: the name must follow the dot directly.
//! - (b) a condition term: `tool:<id>` (`tool:files.write`, `tool:git`) or `plugin:<id>`, the id
//!   ending there or before a `.` or `__`.
//! - (c) a phrase naming a plugin as one: its manifest `name`, whitespace, then `tab`, `plugin`,
//!   `panel` or `pane` (or their plurals): "the Files tab", "the Dashboard plugin". The name is
//!   matched as the manifest writes it (case-sensitive), after a non-word character, and the
//!   closing `*` or backtick of an emphasis after the name is skipped (`**Files** tab`). The last
//!   word must end there: not `Files plugin.json` nor `Files tabs-x`.

use std::collections::BTreeMap;

/// One place a text names a plugin.
#[derive(Debug, PartialEq, Eq)]
pub struct Case {
    /// The line, from 1.
    pub line: usize,
    /// The matched text, e.g. `git.push`, `tool:files.write`, `the Files tab` without its `the`.
    pub text: String,
    /// The id of the plugin it names.
    pub id: String,
}

const LAST_WORDS: [&str; 8] = [
    "tab", "tabs", "plugin", "plugins", "panel", "panels", "pane", "panes",
];

fn is_word(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

fn is_name(c: char) -> bool {
    is_word(c) || c == '-'
}

/// Where `needle` starts in `hay`.
fn starts(hay: &[char], needle: &[char]) -> Vec<usize> {
    let last = (hay.len() + 1).saturating_sub(needle.len());
    let at = |i: &usize| hay[*i..].starts_with(needle);
    (0..last).filter(at).collect()
}

fn chars(s: &str) -> Vec<char> {
    s.chars().collect()
}

/// The cases of `text`; `plugins` maps each shipped id to its manifest `name`.
pub fn cases(text: &str, plugins: &BTreeMap<String, String>) -> Vec<Case> {
    let mut out = Vec::new();
    for (n, line) in text.lines().enumerate() {
        let c = chars(line);
        let mut found = Vec::new();
        for (id, name) in plugins {
            slots(&c, id, &mut found);
            conditions(&c, id, &mut found);
            phrases(&c, id, name, &mut found);
        }
        found.sort();
        out.extend(found.into_iter().map(|(_, text, id)| Case {
            line: n + 1,
            text,
            id,
        }));
    }
    out
}

/// A case found on a line: where it starts, its text and its id.
type Found = Vec<(usize, String, String)>;

fn push(found: &mut Found, c: &[char], (from, to): (usize, usize), id: &str) {
    found.push((from, c[from..to].iter().collect(), id.to_owned()));
}

/// Rule (a).
fn slots(c: &[char], id: &str, found: &mut Found) {
    let id_chars = chars(id);
    for i in starts(c, &id_chars) {
        let before = i.checked_sub(1).map(|k| c[k]);
        if before.is_some_and(|b| is_word(b) || ".:/\\-".contains(b)) {
            continue;
        }
        let mut j = i + id_chars.len();
        if c.get(j) == Some(&'.') {
            j += 1;
        } else if c.get(j) == Some(&'_') && c.get(j + 1) == Some(&'_') {
            j += 2;
        } else {
            continue;
        }
        if !c.get(j).is_some_and(char::is_ascii_alphabetic) {
            continue;
        }
        let mut end = j;
        while end < c.len() && is_name(c[end]) {
            end += 1;
        }
        while matches!(c[end - 1], '-' | '_') {
            end -= 1;
        }
        push(found, c, (i, end), id);
    }
}

/// Rule (b).
fn conditions(c: &[char], id: &str, found: &mut Found) {
    let id_chars = chars(id);
    for prefix in ["tool:", "plugin:"] {
        let prefix = chars(prefix);
        for i in starts(c, &prefix) {
            if i > 0 && is_word(c[i - 1]) {
                continue;
            }
            let from = i + prefix.len();
            if !c[from..].starts_with(&id_chars) {
                continue;
            }
            let after = from + id_chars.len();
            let double = c.get(after) == Some(&'_') && c.get(after + 1) == Some(&'_');
            if !double && c.get(after).is_some_and(|x| is_name(*x)) {
                continue;
            }
            let mut end = after;
            while end < c.len() && (is_name(c[end]) || matches!(c[end], '.' | '*')) {
                end += 1;
            }
            while matches!(c[end - 1], '.' | '-' | '_') {
                end -= 1;
            }
            push(found, c, (i, end), id);
        }
    }
}

/// Rule (c).
fn phrases(c: &[char], id: &str, name: &str, found: &mut Found) {
    let name_chars = chars(name);
    for i in starts(c, &name_chars) {
        if i > 0 && is_word(c[i - 1]) {
            continue;
        }
        let mut j = i + name_chars.len();
        while matches!(c.get(j), Some('*' | '`')) {
            j += 1;
        }
        let gap = j;
        while matches!(c.get(j), Some(' ' | '\t')) {
            j += 1;
        }
        let word = j;
        while c.get(j).is_some_and(|x| x.is_alphabetic()) {
            j += 1;
        }
        let last = c[word..j].iter().collect::<String>();
        if gap == word || !LAST_WORDS.contains(&last.as_str()) {
            continue;
        }
        let continues = match c.get(j) {
            Some(x) if is_name(*x) => true,
            Some('.') => c.get(j + 1).is_some_and(|x| x.is_alphanumeric()),
            _ => false,
        };
        if !continues {
            push(found, c, (i, j), id);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn plugins() -> BTreeMap<String, String> {
        [
            ("files", "Files"),
            ("git", "Git"),
            ("dashboard", "Dashboard"),
            ("web-search", "Web search"),
        ]
        .map(|(id, name)| (id.to_owned(), name.to_owned()))
        .into()
    }

    fn texts(text: &str) -> Vec<String> {
        cases(text, &plugins())
            .into_iter()
            .map(|c| c.text)
            .collect()
    }

    #[test]
    fn a_tool_or_a_slot_is_an_id_then_a_dot_or_two_underscores_then_a_name() {
        assert_eq!(
            texts("Use `git.push`, then files.tree-row."),
            ["git.push", "files.tree-row"]
        );
        assert_eq!(
            texts("dashboard__add_panel and git__status"),
            ["dashboard__add_panel", "git__status"]
        );
        assert_eq!(texts("web-search.run"), ["web-search.run"]);
        // The ids and names of the tools are kept whole; a trailing dash or underscore is not.
        assert_eq!(texts("(git.log_)"), ["git.log"]);
        let case = cases("a\nb git.diff", &plugins());
        assert_eq!(
            case,
            [Case {
                line: 2,
                text: "git.diff".to_owned(),
                id: "git".to_owned()
            }]
        );
        for not in [
            "the git. Then files, git and browser are words",
            "myfiles.x foo.git.bar a/git.push -git.x git.1 git._x git.*",
            "https://git.example.com or \\git.x",
            "filesystem.x gitignore.y Git.push GIT__x",
            "git_x.y git-x.y",
        ] {
            assert!(texts(not).is_empty(), "{not}");
        }
        // A permission kind is matched: the tables say it is another sense, not the matcher.
        assert_eq!(texts("`files.read`"), ["files.read"]);
    }

    #[test]
    fn a_condition_term_is_tool_or_plugin_then_an_id() {
        assert_eq!(texts("when: tool:files.write"), ["tool:files.write"]);
        assert_eq!(
            texts("(tool:git) (plugin:dashboard)"),
            ["tool:git", "plugin:dashboard"]
        );
        assert_eq!(
            texts("tool:files.* and tool:git."),
            ["tool:files.*", "tool:git"]
        );
        assert_eq!(texts("tool:files__write"), ["tool:files__write"]);
        for not in [
            "tool:filesystem",
            "tool:git-x",
            "tool:gitx",
            "mytool:git",
            "tool: git",
            "plugin:other",
        ] {
            assert!(texts(not).is_empty(), "{not}");
        }
    }

    #[test]
    fn a_phrase_is_a_manifest_name_then_tab_plugin_panel_or_pane() {
        assert_eq!(
            texts("the Files tab, the Dashboard plugin"),
            ["Files tab", "Dashboard plugin"]
        );
        assert_eq!(
            texts("Git panels and Git panes, Git tabs, Git plugins"),
            ["Git panels", "Git panes", "Git tabs", "Git plugins"]
        );
        assert_eq!(
            texts("the **Files** tab and the `Git`  plugin"),
            ["Files** tab", "Git`  plugin"]
        );
        assert_eq!(texts("the Web search plugin"), ["Web search plugin"]);
        for not in [
            "the files tab and the Files",
            "Files are listed",
            "Profiles tab and GitHub plugin",
            "Files plugin.json, Files tab-x, Files tabular, Files plugin_x",
            "Filesplugin",
            "the Git repository",
            "a Dashboard\nplugin",
        ] {
            assert!(texts(not).is_empty(), "{not}");
        }
        assert_eq!(texts("Files plugin."), ["Files plugin"]);
    }

    #[test]
    fn a_case_in_an_html_comment_is_found_and_each_is_on_its_line_in_order() {
        let text = "intro\n<!-- when tool:git: use git.push in the Files tab -->\n\ntext git.pull";
        let all = cases(text, &plugins());
        let got: Vec<(usize, &str)> = all.iter().map(|c| (c.line, c.text.as_str())).collect();
        assert_eq!(
            got,
            [
                (2, "tool:git"),
                (2, "git.push"),
                (2, "Files tab"),
                (4, "git.pull")
            ]
        );
    }
}
