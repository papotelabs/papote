//! Writing one tool into, or out of, an agent file's front matter: the person's **Also in the
//! agent's file** in a conversation's tools (wiki: Conversations and agents › Tools of a
//! conversation). Only the `tools` and `disallowedTools` entries are rewritten, each as one
//! flow list on one line; every other line of the file is kept as it was.

use super::filter::{ToolName, glob, map_tool};
use super::parse::{header_fields, split};
use serde_json::Value;

/// What to do with the tool in the file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FileEdit {
    /// Give it: added to `tools` (when the file has one that does not cover it) and taken
    /// off `disallowedTools`.
    Add,
    /// Take it away: off `tools`, and onto `disallowedTools` when a glob of `tools` (or no
    /// `tools` at all) would still give it.
    Remove,
}

/// The text of the agent file `text` with `tool` (a dotted name, never a glob) added or
/// removed; `Ok(None)` when the file already says so.
///
/// # Errors
/// A sentence for the person when the file has no front matter that reads, or when only a
/// glob of `disallowedTools` denies the tool (removing the glob would give more than asked).
pub fn edit_tools(text: &str, tool: &str, edit: FileEdit) -> Result<Option<String>, String> {
    let (header, _) =
        split(text).ok_or("the file does not start with a header between two --- lines")?;
    let fields = header_fields(header).map_err(|p| p.message)?;
    let mut tools = raw_list(fields.get("tools"));
    let mut deny = raw_list(fields.get("disallowedTools")).unwrap_or_default();
    let covers = |list: &[String]| list.iter().any(|n| matches(n, tool, true));
    let (tools_before, deny_before) = (tools.clone(), deny.clone());
    match edit {
        FileEdit::Add => {
            deny.retain(|n| !matches(n, tool, false));
            if covers(&deny) {
                return Err(format!(
                    "its disallowedTools denies {tool} through a pattern: edit the file to give it"
                ));
            }
            if let Some(list) = &mut tools
                && !covers(list)
            {
                list.push(tool.to_owned());
            }
        }
        FileEdit::Remove => {
            if let Some(list) = &mut tools {
                list.retain(|n| !matches(n, tool, false));
            }
            let still = tools.as_deref().is_none_or(covers);
            if still && !covers(&deny) {
                deny.push(tool.to_owned());
            }
        }
    }
    if tools == tools_before && deny == deny_before {
        return Ok(None);
    }
    let start = offset(text, header);
    let mut lines: Vec<String> = header.lines().map(str::to_owned).collect();
    if tools != tools_before {
        set_entry(&mut lines, "tools", tools.as_deref());
    }
    if deny != deny_before {
        set_entry(
            &mut lines,
            "disallowedTools",
            Some(&deny).filter(|d| !d.is_empty()).map(Vec::as_slice),
        );
    }
    // The file's own line ending, so the rewritten header does not differ from its body's.
    let eol = if header.contains("\r\n") {
        "\r\n"
    } else {
        "\n"
    };
    let mut out = String::with_capacity(text.len() + tool.len() + 8);
    out.push_str(&text[..start]);
    for line in &lines {
        out.push_str(line);
        out.push_str(eol);
    }
    out.push_str(&text[start + header.len()..]);
    Ok(Some(out))
}

/// Where `part`, a slice of `text`, starts in it.
fn offset(text: &str, part: &str) -> usize {
    (part.as_ptr() as usize).saturating_sub(text.as_ptr() as usize)
}

/// An entry's names as written: a list, or Claude Code's comma-separated string. `None` when
/// the entry is absent or null.
fn raw_list(value: Option<&Value>) -> Option<Vec<String>> {
    match value? {
        Value::String(s) => Some(
            s.split(',')
                .map(|t| t.trim().to_owned())
                .filter(|t| !t.is_empty())
                .collect(),
        ),
        Value::Array(items) => Some(
            items
                .iter()
                .filter_map(Value::as_str)
                .map(|s| s.trim().to_owned())
                .collect(),
        ),
        _ => None,
    }
}

/// Whether the name `written` in a list (a Claude Code name, a Papote name or glob) stands for
/// `tool`: by glob when `globs`, else only as written out.
fn matches(written: &str, tool: &str, globs: bool) -> bool {
    match map_tool(written) {
        ToolName::Papote(name) if globs => glob(&name, tool),
        ToolName::Papote(name) => name == tool,
        ToolName::Unmapped => false,
    }
}

/// Replaces the entry `key` of `lines` (its line and the indented or `- ` lines under it) with
/// one flow-list line, adds it at the end when absent, or removes it for `None`.
fn set_entry(lines: &mut Vec<String>, key: &str, names: Option<&[String]>) {
    let new = names.map(|n| {
        let items: Vec<String> = n.iter().map(|s| flow_item(s)).collect();
        format!("{key}: [{}]", items.join(", "))
    });
    let at = lines.iter().position(|l| {
        l.strip_prefix(key)
            .is_some_and(|rest| rest.trim_start().starts_with(':'))
    });
    let Some(at) = at else {
        lines.extend(new);
        return;
    };
    // The entry ends at its last item (or indented continuation); a comment or blank line is
    // the entry's only when an item follows it, and it stays where it was.
    let is_filler = |l: &String| l.trim().is_empty() || l.trim_start().starts_with('#');
    let mut end = at + 1;
    for (i, l) in lines.iter().enumerate().skip(at + 1) {
        if is_filler(l) {
            continue;
        }
        if !(l.starts_with([' ', '\t']) || l.trim_start().starts_with("- ")) {
            break;
        }
        end = i + 1;
    }
    let kept: Vec<String> = lines[at + 1..end]
        .iter()
        .filter(|l| is_filler(l))
        .cloned()
        .collect();
    lines.splice(at..end, new.into_iter().chain(kept));
}

/// A name as an item of a YAML flow list: bare when it is only letters, digits and `._-`,
/// else double-quoted (a leading `*` would read as an alias).
fn flow_item(name: &str) -> String {
    if !name.is_empty()
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-'))
    {
        name.to_owned()
    } else {
        format!("\"{}\"", name.replace('\\', "\\\\").replace('"', "\\\""))
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)] // a broken test setup panics: that is a failing test
mod tests {
    use super::*;
    use crate::agent_file::parse;

    fn file(header: &str) -> String {
        format!("---\nname: a\ndescription: Works.\n{header}---\nBody stays.\n")
    }

    fn lists(text: &str) -> (Option<Vec<String>>, Vec<String>) {
        let p = parse(text).unwrap();
        (p.tools, p.disallowed_tools)
    }

    #[test]
    fn adding_appends_to_the_allowlist_and_keeps_the_rest_of_the_file() {
        let text = file("tools:\n  - files.read\n  - Bash\n# kept\n");
        let out = edit_tools(&text, "papote.read_conversation", FileEdit::Add)
            .unwrap()
            .unwrap();
        assert!(
            out.contains("# kept\n") && out.ends_with("---\nBody stays.\n"),
            "{out}"
        );
        let (tools, _) = lists(&out);
        assert_eq!(
            tools.unwrap(),
            [
                "files.read",
                "papote.run_trimmed",
                "papote.read_conversation"
            ]
        );
    }

    #[test]
    fn a_crlf_file_keeps_its_line_endings_in_the_header_and_the_body() {
        let text =
            "---\r\nname: a\r\ndescription: Works.\r\ntools:\r\n  - files.read\r\n---\r\nBody.\r\n";
        let out = edit_tools(text, "git.push", FileEdit::Add)
            .unwrap()
            .unwrap();
        assert_eq!(
            out,
            "---\r\nname: a\r\ndescription: Works.\r\ntools: [files.read, git.push]\r\n---\r\nBody.\r\n"
        );
        assert_eq!(lists(&out).0.unwrap(), ["files.read", "git.push"]);
    }

    #[test]
    fn comments_and_blank_lines_in_the_header_stay_where_they_are() {
        let text = file(
            "tools:\n  - files.read\n  # between\n  - Bash\n  # keep this\n\n# before the next\nmodel: x\n",
        );
        let out = edit_tools(&text, "git.push", FileEdit::Add)
            .unwrap()
            .unwrap();
        let kept = "tools: [files.read, Bash, git.push]\n  # between\n  # keep this\n\n\
                    # before the next\nmodel: x\n";
        assert_eq!(out, file(kept));
    }

    #[test]
    fn adding_takes_the_tool_off_the_denylist_and_says_nothing_when_already_given() {
        let text = file("disallowedTools: [git.push, files.write]\n");
        let out = edit_tools(&text, "git.push", FileEdit::Add)
            .unwrap()
            .unwrap();
        assert_eq!(lists(&out), (None, vec!["files.write".to_owned()]));
        assert_eq!(edit_tools(&out, "git.push", FileEdit::Add).unwrap(), None);
        let globbed = file("tools: [\"git.*\"]\n");
        assert_eq!(
            edit_tools(&globbed, "git.push", FileEdit::Add).unwrap(),
            None
        );
        let denied = file("disallowedTools: [\"git.*\"]\n");
        assert!(edit_tools(&denied, "git.push", FileEdit::Add).is_err());
    }

    #[test]
    fn removing_drops_the_name_or_denies_what_a_glob_still_gives() {
        let text = file("tools: [files.read, git.push]\n");
        let out = edit_tools(&text, "git.push", FileEdit::Remove)
            .unwrap()
            .unwrap();
        assert_eq!(lists(&out), (Some(vec!["files.read".to_owned()]), vec![]));
        let open = file("");
        let out = edit_tools(&open, "git.push", FileEdit::Remove)
            .unwrap()
            .unwrap();
        assert_eq!(lists(&out), (None, vec!["git.push".to_owned()]));
        let globbed = file("tools: [\"git.*\"]\n");
        let out = edit_tools(&globbed, "git.push", FileEdit::Remove)
            .unwrap()
            .unwrap();
        assert_eq!(
            lists(&out),
            (Some(vec!["git.*".to_owned()]), vec!["git.push".to_owned()])
        );
    }
}
