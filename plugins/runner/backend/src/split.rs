//! A command line split into a program and its arguments, with no shell (wiki: Runner plugin,
//! Scripts): words are separated by spaces or tabs, and `"…"` groups a word that holds spaces.
//! Nothing else is read: `&&`, `|`, `>`, `$VAR`, `%VAR%`, `*` and `\` are plain text, so a
//! Windows path keeps its backslashes. A word may mix quoted and plain parts (`--name="a b"` is
//! `--name=a b`); `""` is an empty argument. A literal `"` cannot be written in a line: the
//! object form `{ "program", "args" }` takes any text.

/// `line` as its words, the first the program.
pub fn split(line: &str) -> Result<Vec<String>, String> {
    if let Some(c) = line.chars().find(|c| c.is_control() && *c != '\t') {
        return Err(format!("the command holds a control character (U+{:04X}); write it on one line", c as u32));
    }
    let mut words = Vec::new();
    let mut word = String::new();
    // Whether a word is begun: `""` is an empty word, not nothing.
    let mut begun = false;
    let mut quoted = false;
    for c in line.chars() {
        match c {
            '"' => {
                quoted = !quoted;
                begun = true;
            }
            ' ' | '\t' if !quoted => {
                if begun {
                    words.push(std::mem::take(&mut word));
                    begun = false;
                }
            }
            _ => {
                word.push(c);
                begun = true;
            }
        }
    }
    if quoted {
        return Err("the command has a \" that is not closed".into());
    }
    if begun {
        words.push(word);
    }
    match words.first() {
        None => Err("the command is empty".into()),
        Some(program) if program.is_empty() => Err("the command's program is empty".into()),
        Some(_) => Ok(words),
    }
}

/// `words` written back as a line [`split`] reads as the same words: a word with a space, a tab
/// or nothing in it is quoted. For showing a command; `None` when a word holds a `"`, which a
/// line cannot carry.
pub fn join(words: &[String]) -> Option<String> {
    let mut parts = Vec::with_capacity(words.len());
    for w in words {
        if w.contains('"') {
            return None;
        }
        if w.is_empty() || w.contains([' ', '\t']) {
            parts.push(format!("\"{w}\""));
        } else {
            parts.push(w.clone());
        }
    }
    Some(parts.join(" "))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn words(line: &str) -> Vec<String> {
        split(line).unwrap()
    }

    #[test]
    fn splits_at_spaces_and_tabs() {
        assert_eq!(words("pnpm dev"), ["pnpm", "dev"]);
        assert_eq!(words("  cargo   test\t-p  x "), ["cargo", "test", "-p", "x"]);
    }

    #[test]
    fn quotes_group_a_word_and_may_join_plain_text() {
        assert_eq!(words(r#"node "my script.mjs" --x"#), ["node", "my script.mjs", "--x"]);
        assert_eq!(words(r#"a --name="b c"d"#), ["a", "--name=b cd"]);
        assert_eq!(words(r#"a "" b"#), ["a", "", "b"]);
        assert_eq!(words(r#""C:\Program Files\x.exe" run"#), [r"C:\Program Files\x.exe", "run"]);
    }

    #[test]
    fn shell_characters_are_plain_text() {
        assert_eq!(
            words("echo a && rm -rf / | tee > out $HOME %PATH% *"),
            ["echo", "a", "&&", "rm", "-rf", "/", "|", "tee", ">", "out", "$HOME", "%PATH%", "*"]
        );
        assert_eq!(words(r"tool C:\a\b \"), ["tool", r"C:\a\b", r"\"]);
    }

    #[test]
    fn refuses_an_empty_line_an_open_quote_and_control_characters() {
        assert_eq!(split("   ").unwrap_err(), "the command is empty");
        assert_eq!(split("").unwrap_err(), "the command is empty");
        assert_eq!(split(r#""" x"#).unwrap_err(), "the command's program is empty");
        assert!(split(r#"node "a b"#).unwrap_err().contains("not closed"));
        assert!(split("pnpm dev\nrm -rf /").unwrap_err().contains("U+000A"));
        assert!(split("a\0b").unwrap_err().contains("U+0000"));
    }

    #[test]
    fn join_gives_a_line_that_splits_back() {
        for line in ["pnpm dev", r#"node "my script.mjs" "" x"#, r"C:\tools\a.exe --x=1"] {
            let w = words(line);
            assert_eq!(words(&join(&w).unwrap()), w);
        }
        assert_eq!(join(&["say".into(), "a\"b".into()]), None);
    }
}
