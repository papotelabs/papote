//! The file opened before a workspace-wide symbol search. tsserver searches only the projects of
//! the files it has open, so the file must belong to the app's project: one under the folders the
//! root `tsconfig.json` includes, else under `src/`, else the first source file breadth first.
//! A tool's config at the top (`vite.config.ts`, `eslint.config.js`) belongs to a project of its
//! own (`tsconfig.node.json`, or an inferred one), so it comes last.

use std::collections::VecDeque;
use std::path::Path;

use serde_json::Value;

use crate::paths;

/// How many folders the search looks into at most, so a huge tree cannot hold a call.
const MAX_FOLDERS: usize = 200;

/// A source file of the workspace at `base`, relative, `/`-separated; `None` when there is none.
pub fn project_file(base: &Path) -> Option<String> {
    let mut budget = MAX_FOLDERS;
    let mut starts = included_folders(base);
    starts.push("src".to_owned());
    for start in starts.iter().filter(|start| !start.is_empty()) {
        if let Some(found) = first_source(base, start, &mut budget, false) {
            return Some(found);
        }
    }
    first_source(base, "", &mut budget, false).or_else(|| first_source(base, "", &mut budget, true))
}

/// The leading folders of the root `tsconfig.json`'s `include` patterns (`src/**/*` → `src`).
fn included_folders(base: &Path) -> Vec<String> {
    let Ok(text) = std::fs::read_to_string(base.join("tsconfig.json")) else { return Vec::new() };
    let Ok(config) = serde_json::from_str::<Value>(&without_comments(&text)) else { return Vec::new() };
    let patterns = config.get("include").and_then(Value::as_array).into_iter().flatten().filter_map(Value::as_str);
    patterns
        .map(|pattern| {
            let parts: Vec<&str> = pattern.trim_start_matches("./").split('/').take_while(|part| !part.contains(['*', '?', '{']) && *part != "..").collect();
            // A pattern naming a file leaves a path that is not a folder: dropped below.
            parts.join("/").trim_end_matches('/').to_owned()
        })
        .filter(|folder| !folder.is_empty() && base.join(folder).is_dir())
        .collect()
}

/// JSON with comments and trailing commas (a tsconfig) as JSON.
fn without_comments(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars().peekable();
    let mut in_string = false;
    while let Some(c) = chars.next() {
        if in_string {
            out.push(c);
            in_string = string_continues(c, &mut chars, &mut out);
            continue;
        }
        match (c, chars.peek()) {
            ('"', _) => {
                in_string = true;
                out.push(c);
            }
            ('/', Some('/')) => while chars.next_if(|next| *next != '\n').is_some() {},
            ('/', Some('*')) => {
                chars.next();
                skip_block_comment(&mut chars);
            }
            _ => out.push(c),
        }
    }
    without_trailing_commas(&out)
}

/// Whether the string goes on after `c`, one of its characters: an escape takes the next one too.
fn string_continues(c: char, chars: &mut std::iter::Peekable<std::str::Chars<'_>>, out: &mut String) -> bool {
    if c == '\\' {
        out.extend(chars.next());
    }
    c != '"'
}

/// Skips the rest of a block comment, whose `/*` is read, up to and including its `*/`.
fn skip_block_comment(chars: &mut std::iter::Peekable<std::str::Chars<'_>>) {
    let mut last = ' ';
    for next in chars.by_ref() {
        if last == '*' && next == '/' {
            break;
        }
        last = next;
    }
}

/// Whether a comma, followed by `rest`, is a trailing one: the next thing is a closing bracket.
fn is_trailing_comma(rest: &[char]) -> bool {
    rest.iter().find(|next| !next.is_whitespace()).is_some_and(|next| *next == '}' || *next == ']')
}

/// JSON with trailing commas (`[1, 2,]`) as JSON.
fn without_trailing_commas(text: &str) -> String {
    let chars: Vec<char> = text.chars().collect();
    let mut out = String::with_capacity(text.len());
    let mut in_string = false;
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        if in_string {
            if c == '\\' {
                out.push(c);
                i += 1;
            }
            in_string = c != '"';
        } else if c == '"' {
            in_string = true;
        } else if c == ',' && is_trailing_comma(&chars[i + 1..]) {
            i += 1;
            continue;
        }
        if let Some(c) = chars.get(i) {
            out.push(*c);
        }
        i += 1;
    }
    out
}

/// The first source file under `start`, breadth first, skipping dependencies, build output and
/// hidden folders, and, at the top unless `configs`, a tool's config file.
fn first_source(base: &Path, start: &str, budget: &mut usize, configs: bool) -> Option<String> {
    let mut folders = VecDeque::from([start.to_owned()]);
    while let Some(folder) = folders.pop_front() {
        if *budget == 0 {
            return None;
        }
        *budget -= 1;
        if let Some(found) = scan_folder(base, &folder, configs, &mut folders) {
            return Some(found);
        }
    }
    None
}

/// The first wanted source file directly in `folder`, queueing its subfolders on `folders`.
fn scan_folder(base: &Path, folder: &str, configs: bool, folders: &mut VecDeque<String>) -> Option<String> {
    for (name, is_dir) in sorted_entries(base, folder) {
        let path = if folder.is_empty() { name.clone() } else { format!("{folder}/{name}") };
        if is_dir {
            if !skipped_folder(&name) && !configs {
                folders.push_back(path);
            }
        } else if is_wanted_source(&path, &name, folder.is_empty(), configs) {
            return Some(path);
        }
    }
    None
}

/// Whether the file `name` at `path` is a source file of the kind asked: a tool's config file at
/// the top when `configs`, any other when not.
fn is_wanted_source(path: &str, name: &str, at_top: bool, configs: bool) -> bool {
    paths::is_source(path) && !name.ends_with(".d.ts") && (at_top && is_tool_config(name)) == configs
}

/// A tool's config file at the top (`vite.config.ts`, `eslint.config.mjs`).
fn is_tool_config(name: &str) -> bool {
    name.contains(".config.")
}

/// Folders the search never enters: dependencies, build output, hidden ones.
fn skipped_folder(name: &str) -> bool {
    name == "node_modules" || name == "dist" || name == "target" || name.starts_with('.')
}

/// The entries of a folder of `base` (empty: `base`) as (name, is a folder), sorted; empty when unreadable.
fn sorted_entries(base: &Path, folder: &str) -> Vec<(String, bool)> {
    let Ok(entries) = std::fs::read_dir(base.join(folder)) else { return Vec::new() };
    let mut names: Vec<(String, bool)> =
        entries.filter_map(Result::ok).filter_map(|entry| Some((entry.file_name().into_string().ok()?, entry.file_type().ok()?.is_dir()))).collect();
    names.sort();
    names
}

#[cfg(test)]
mod tests {
    use super::*;

    fn workspace(name: &str, files: &[(&str, &str)]) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("papote-ts-project-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        for (path, text) in files {
            let file = dir.join(path);
            std::fs::create_dir_all(file.parent().expect("a folder")).expect("folder");
            std::fs::write(file, text).expect("written");
        }
        dir
    }

    #[test]
    fn the_apps_source_wins_over_a_tool_config_at_the_top() {
        let dir = workspace("src", &[("eslint.config.js", ""), ("vite.config.ts", ""), ("src/main.ts", ""), ("node_modules/a/index.ts", "")]);
        assert_eq!(project_file(&dir).as_deref(), Some("src/main.ts"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_folders_tsconfig_includes_come_first() {
        let tsconfig = "{\n  // the app\n  \"compilerOptions\": { \"strict\": true, },\n  \"include\": [\"app/**/*\", \"types/*.d.ts\"], /* end */\n}\n";
        let dir = workspace("include", &[("tsconfig.json", tsconfig), ("app/ui/view.tsx", ""), ("src/old.ts", ""), ("types/a.d.ts", "")]);
        assert_eq!(project_file(&dir).as_deref(), Some("app/ui/view.tsx"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn breadth_first_then_a_config_as_a_last_resort() {
        let dir = workspace("bfs", &[("lib/deep/a.ts", ""), ("index.js", ""), (".hidden/b.ts", "")]);
        assert_eq!(project_file(&dir).as_deref(), Some("index.js"));
        let dir_only_config = workspace("config", &[("vite.config.ts", ""), ("dist/x.js", "")]);
        assert_eq!(project_file(&dir_only_config).as_deref(), Some("vite.config.ts"));
        let empty = workspace("empty", &[("README.md", "")]);
        assert_eq!(project_file(&empty), None);
        for dir in [dir, dir_only_config, empty] {
            let _ = std::fs::remove_dir_all(&dir);
        }
    }

    #[test]
    fn comments_and_trailing_commas_are_dropped_but_not_inside_strings() {
        let text = "{ \"a\": \"// not a comment, }\", /* x */ \"b\": [1, 2,], }";
        let value: Value = serde_json::from_str(&without_comments(text)).expect("JSON");
        assert_eq!(value["a"], "// not a comment, }");
        assert_eq!(value["b"], serde_json::json!([1, 2]));
    }
}
