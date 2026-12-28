//! The one plain sentence a `turn-finished` entry quotes from the turn's last answer
//! ([`super::bell`]). An answer is Markdown and often holds what the bell cannot show (code, a
//! table, a tool's JSON, an id), so it is read line by line, with no Markdown parser: what is
//! not recognised stays as written.

/// A line that is one token longer than this is an id, a hash, a path or a URL, not prose.
const LONE_TOKEN_MAX: usize = 24;

/// The first sentence of the first paragraph of prose in `answer` (Markdown); `None` when it
/// holds none. Fenced code, table rows, JSON and lone long tokens are passed over; a heading
/// is quoted only when nothing else is prose (`## Summary` says less than the line under it).
pub(super) fn plain_sentence(answer: &str) -> Option<String> {
    let (mut heading, mut fenced) = (None, false);
    let mut lines = answer.lines().map(str::trim);
    while let Some(line) = lines.next() {
        if line.starts_with("```") || line.starts_with("~~~") {
            fenced = !fenced;
            continue;
        }
        if fenced || line.starts_with('|') || is_json(line) {
            continue;
        }
        let title = line.strip_prefix('#').map(|t| t.trim_matches('#'));
        let title = title.filter(|t| t.starts_with(' '));
        let text = plain(title.unwrap_or(line));
        let lone = !text.contains(' ') && text.chars().count() > LONE_TOKEN_MAX;
        if lone || !text.chars().any(char::is_alphabetic) {
            continue;
        }
        if title.is_none() {
            // With the lines its paragraph goes on with: those that start with a letter.
            let more = lines.take_while(|l| l.starts_with(char::is_alphabetic));
            let paragraph = more.fold(text, |all, l| all + " " + &plain(l));
            return Some(first_sentence(&paragraph).to_owned());
        }
        heading = heading.or(Some(text));
    }
    heading
}

/// A line of JSON: a whole value, a bracket alone, or one member of an object written over
/// several lines (`"key": value,`).
fn is_json(line: &str) -> bool {
    let line = line.trim_end_matches(',');
    matches!(line, "{" | "}" | "[" | "]" | "[{" | "}]")
        || (line.starts_with(['"', '{']) && line.contains("\":"))
        || serde_json::from_str::<serde_json::Value>(line).is_ok()
}

/// `line` without its leading quote, list and task marks, `**` and backticks; `[text](url)`,
/// `[[wiki:Page]]` and `[[file:path]]` read as their text. `_` and a lone `*` stay:
/// `snake_case` and `*.rs` are more common than emphasis.
fn plain(line: &str) -> String {
    let mut text = line.trim_start_matches(['>', ' ']);
    let numbered = text.trim_start_matches(|c: char| c.is_ascii_digit());
    if numbered.len() < text.len() {
        let rest = numbered.strip_prefix(". ");
        text = rest.or(numbered.strip_prefix(") ")).unwrap_or(text);
    }
    for mark in ["- ", "* ", "+ ", "[ ] ", "[x] ", "[X] "] {
        text = text.strip_prefix(mark).unwrap_or(text).trim_start();
    }
    let mut text = text.replace("**", "").replace('`', "");
    let bare = text.replace("[[wiki:", "").replace("[[file:", "");
    if bare.len() < text.len() {
        text = bare.replace("]]", "");
    }
    // One pass: what was read is not read again, and with no `)` left no link can close.
    let (mut out, mut rest) = (String::new(), text.trim());
    while let Some((before, after)) = rest.split_once("](")
        && let Some((target, tail)) = after.split_once(')')
    {
        match before.rsplit_once('[') {
            Some((lead, label)) => out.extend([lead, label]),
            None => out.extend([before, "](", target, ")"]),
        }
        rest = tail;
    }
    out + rest
}

/// `text` up to the end of its first sentence: a `.`, `!`, `?` or `…` (and what closes with
/// it) followed by a space and something that is not a lower-case letter, so `e.g. the` goes
/// on. All of `text` when it has no such end.
fn first_sentence(text: &str) -> &str {
    let ends = text.char_indices().filter(|(_, c)| ".!?…".contains(*c));
    for (at, c) in ends {
        let rest = text[at + c.len_utf8()..].trim_start_matches(['"', '\'', ')', '”', '’', '»']);
        if rest.starts_with(' ') && !rest.trim_start().starts_with(char::is_lowercase) {
            return &text[..text.len() - rest.len()];
        }
    }
    text
}

#[cfg(test)]
mod tests {
    use super::plain_sentence;

    /// Each case is `answer => what is quoted`, nothing after the arrow when nothing is.
    #[test]
    fn an_answer_is_quoted_as_its_first_plain_sentence() {
        let cases = [
            // The first sentence of the first line of prose.
            "The build is green. I also updated it. => The build is green.",
            "All done:\nthe build is green. More. => All done: the build is green.",
            "Here is what changed:\n- one\n2. two => Here is what changed:",
            "It works, e.g. on Windows. Next step. => It works, e.g. on Windows.",
            "Bumped to 1.2.3 in Cargo.toml. Done. => Bumped to 1.2.3 in Cargo.toml.",
            "He said \"stop.\" Then left. => He said \"stop.\"",
            "Really?! Yes. => Really?!",
            "C’est prêt… Voilà. Fin. => C’est prêt…",
            "日本語の文。次の文。 => 日本語の文。次の文。",
            // What is not prose is passed over.
            "```json\n{ \"ok\": true }\n```\n\nThe tests pass. => The tests pass.",
            "| File | Lines |\n|---|---|\n| a.rs | 12 |\n---\nDone. => Done.",
            "{\n  \"name\": \"papote\",\n  \"tags\": [\n    \"a\"\n  ]\n},\n[1, 2]\nDone. => Done.",
            "c_01MAT3PNG6A12FK3JYM62Z4VYN\nThat is its id. => That is its id.",
            " =>",
            "   \n\n =>",
            "```rust\nfn main() {} =>",
            "{\"ok\":true} =>",
            "| a | b |\n|---|---|\n| 1 | 2 | =>",
            "`da9ff48310582575267ec82539503bc43cd48be9` =>",
            "https://github.com/papotelabs/papote/pull/226 =>",
            "12 / 12\n--- =>",
            // A heading only when nothing else is prose, and then the first one.
            "## Summary\n\nThe fix is in. It is small. => The fix is in.",
            "# Report ##\n### Second\n```\nok\n``` => Report",
            "#226 is merged. Next. => #226 is merged.",
            // Marks are dropped, a link reads as its text.
            "- [x] Fixed the title. More.\n- [ ] Next => Fixed the title.",
            "3. Third step => Third step",
            "> Quoted words. And more. => Quoted words.",
            "**Done.** The rest follows. => Done.",
            "I ran `cargo test -p papote-core`. It passed. => I ran cargo test -p papote-core.",
            "See [the page](https://papote.dev/a) now. => See the page now.",
            "Read [[wiki:Version numbering]] and [[file:a.rs]]. => Read Version numbering and a.rs.",
            // What is not recognised stays as written.
            "The snake_case_name and *.rs stay. => The snake_case_name and *.rs stay.",
            "A Vec<u8>, a [bracket] and 3.5 s stay. => A Vec<u8>, a [bracket] and 3.5 s stay.",
        ];
        for (answer, wanted) in cases.iter().filter_map(|case| case.split_once(" =>")) {
            let wanted = Some(wanted.trim()).filter(|w| !w.is_empty());
            assert_eq!(plain_sentence(answer).as_deref(), wanted, "{answer}");
        }
        let brackets = format!("{} end of it.", "](".repeat(20_000));
        assert_eq!(plain_sentence(&brackets), Some(brackets), "read once");
    }
}
