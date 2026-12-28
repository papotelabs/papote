//! A command's `argv` as one line for the person who judges it on the gate's card. Each
//! argument is a word of its own: one a shell would read otherwise (spaces, quotes, `;`, `|`,
//! `&`, `$`, `<`, `>`, a backtick…) is put in double quotes, so `["git", "status;", "rm"]`
//! never reads as a chain of two commands. No shell runs it: the program gets `argv` as is.

/// What makes an argument be quoted: whitespace, quotes, and what a shell reads as syntax.
const QUOTED: [char; 22] = [
    ' ', '\t', '\n', '\r', '"', '\'', '`', ';', '|', '&', '$', '<', '>', '(', ')', '*', '?', '[',
    ']', '#', '~', '!',
];

/// `argv` as one line: an argument holding one of [`QUOTED`], or empty, in double quotes, with
/// `\`, `"`, `$` and a backtick escaped by a backslash inside them.
pub(super) fn shell_words(argv: &[String]) -> String {
    argv.iter()
        .map(|a| {
            if !a.is_empty() && !a.contains(QUOTED) {
                return a.clone();
            }
            let mut quoted = String::with_capacity(a.len() + 2);
            quoted.push('"');
            for c in a.chars() {
                if matches!(c, '\\' | '"' | '$' | '`') {
                    quoted.push('\\');
                }
                quoted.push(c);
            }
            quoted.push('"');
            quoted
        })
        .collect::<Vec<_>>()
        .join(" ")
}

#[cfg(test)]
mod tests {
    use super::shell_words;

    fn line(argv: &[&str]) -> String {
        shell_words(&argv.iter().map(|a| (*a).to_owned()).collect::<Vec<_>>())
    }

    #[test]
    fn an_argument_a_shell_would_read_as_syntax_is_quoted() {
        assert_eq!(
            line(&["git", "status;", "rm", "-rf", "x"]),
            r#"git "status;" rm -rf x"#
        );
        assert_eq!(
            line(&["a|b", "c&&d", "$HOME", "`id`"]),
            r#""a|b" "c&&d" "\$HOME" "\`id\`""#
        );
        assert_eq!(line(&["echo", ">", "f"]), r#"echo ">" f"#);
        assert_eq!(
            line(&["cargo", "test", "-p", "papote-core"]),
            "cargo test -p papote-core"
        );
    }

    #[test]
    fn quotes_and_backslashes_inside_quotes_are_escaped() {
        assert_eq!(line(&[r#"a\"b"#]), r#""a\\\"b""#);
        assert_eq!(line(&["a b\\"]), r#""a b\\""#);
        assert_eq!(line(&[""]), r#""""#);
        // A path alone keeps its backslashes as they are.
        assert_eq!(line(&[r"C:\src\x.rs"]), r"C:\src\x.rs");
    }
}
