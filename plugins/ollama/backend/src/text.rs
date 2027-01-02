//! Text read from outside (ollama.com's page, `ollama`'s output), made safe to show: HTML
//! entities decoded, tags and terminal escapes dropped, control and direction-changing
//! characters removed, spaces collapsed, long text cut.

/// `&amp;`, `&lt;`, `&gt;`, `&quot;`, `&#39;`, `&apos;`, `&nbsp;`, `&#NNN;` and `&#xHH;`
/// decoded; anything else kept as written.
pub fn decode(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find('&') {
        out.push_str(&rest[..at]);
        rest = &rest[at..];
        let end = rest.bytes().take(12).position(|b| b == b';');
        let entity = end.map(|e| &rest[1..e]);
        let decoded = entity.and_then(|e| match e {
            "amp" => Some('&'),
            "lt" => Some('<'),
            "gt" => Some('>'),
            "quot" => Some('"'),
            "apos" => Some('\''),
            "nbsp" => Some(' '),
            _ => e
                .strip_prefix("#x")
                .or_else(|| e.strip_prefix("#X"))
                .and_then(|h| u32::from_str_radix(h, 16).ok())
                .or_else(|| e.strip_prefix('#').and_then(|d| d.parse().ok()))
                .and_then(char::from_u32),
        });
        match (decoded, end) {
            (Some(c), Some(e)) => {
                out.push(c);
                rest = &rest[e + 1..];
            }
            _ => {
                out.push('&');
                rest = &rest[1..];
            }
        }
    }
    out.push_str(rest);
    out
}

/// `text` without its `<…>` tags.
pub fn strip_tags(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut inside = false;
    for c in text.chars() {
        match c {
            '<' => inside = true,
            '>' if inside => inside = false,
            _ if !inside => out.push(c),
            _ => {}
        }
    }
    out
}

/// Whether `c` changes the direction of the text around it, or hides as a mark.
fn is_direction(c: char) -> bool {
    matches!(c, '\u{200E}' | '\u{200F}' | '\u{061C}' | '\u{202A}'..='\u{202E}' | '\u{2066}'..='\u{2069}')
}

/// One line: control and direction characters removed, every run of spaces one space, trimmed.
pub fn clean(text: &str) -> String {
    let kept: String = text
        .chars()
        .map(|c| if c.is_whitespace() { ' ' } else { c })
        .filter(|c| !c.is_control() && !is_direction(*c))
        .collect();
    kept.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// At most `max` characters, an ellipsis after when cut.
pub fn cut(text: &str, max: usize) -> String {
    match text.char_indices().nth(max) {
        Some((at, _)) => format!("{}…", &text[..at]),
        None => text.to_owned(),
    }
}

/// A terminal's output without its escape sequences (colours, cursor moves, the line's erase),
/// each carriage return a line break, so a redrawn progress line reads as lines.
pub fn strip_terminal(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '\u{1b}' => match chars.next() {
                // CSI: parameters, then one final byte from `@` to `~`.
                Some('[') => {
                    for n in chars.by_ref() {
                        if ('@'..='~').contains(&n) {
                            break;
                        }
                    }
                }
                // OSC: up to BEL or ESC \.
                Some(']') => {
                    while let Some(n) = chars.next() {
                        if n == '\u{7}' || (n == '\u{1b}' && chars.next_if_eq(&'\\').is_some()) {
                            break;
                        }
                    }
                }
                _ => {}
            },
            '\r' => out.push('\n'),
            _ => out.push(c),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decodes_the_entities_a_page_holds_and_keeps_the_rest() {
        assert_eq!(
            decode("Alibaba&#39;s &amp; &lt;b&gt; &quot;x&quot; &#x41;&#66;"),
            "Alibaba's & <b> \"x\" AB"
        );
        assert_eq!(
            decode("a & b &unknown; &#xZZ; &"),
            "a & b &unknown; &#xZZ; &"
        );
        assert_eq!(decode("&#1114112;"), "&#1114112;", "no such character");
    }

    #[test]
    fn strips_tags_and_cleans_a_line() {
        assert_eq!(strip_tags("a <b class=\"x\">bold</b> c"), "a bold c");
        let hostile = "a\u{202E}b\u{7}\n\t c\u{2066} ".to_owned();
        assert_eq!(clean(&hostile), "ab c");
        assert_eq!(cut("abcdef", 3), "abc…");
        assert_eq!(cut("abc", 3), "abc");
    }

    #[test]
    fn strips_a_terminals_escapes() {
        let redraw =
            "\u{1b}[?25l\u{1b}[2Kpulling abc:  41%\u{1b}[K\rpulling abc:  42%\u{1b}]0;title\u{7}\n";
        assert_eq!(
            strip_terminal(redraw),
            "pulling abc:  41%\npulling abc:  42%\n"
        );
        assert_eq!(strip_terminal("\u{1b}]8;;x\u{1b}\\link"), "link");
    }
}
