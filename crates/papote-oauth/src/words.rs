//! A server's words made safe to show the person: one line, cut short, and any
//! `Authorization` value they quote hidden ([`hide_authorization`]). Used for the flow's
//! errors here and for every error of the MCP client.

use papote_core::link::secrets::HIDDEN;

/// Most characters of the server's own words quoted in an error.
pub const MAX_WORDS: usize = 300;

/// A server's text, safe to show: one line, controls made spaces, any `Authorization` value
/// hidden ([`hide_authorization`]), cut to [`MAX_WORDS`].
pub fn server_words(text: &str) -> String {
    let line: String = text
        .chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    let line = hide_authorization(&line);
    if line.chars().count() <= MAX_WORDS {
        return line;
    }
    let cut: String = line.chars().take(MAX_WORDS).collect();
    format!("{cut}…")
}

/// Shortest word after a bare `Bearer` taken for a token: shorter ones are the words of a
/// sentence ("a bearer token"), or a challenge's `realm=`.
const MIN_BEARER_TOKEN: usize = 8;

/// `text` with the value of every `Authorization` it quotes hidden: after `Authorization`
/// and a `:` or `=` (and a scheme such as `Bearer `, kept), and after a bare `Bearer ` a word
/// of at least [`MIN_BEARER_TOKEN`] characters. A server that echoes the request's headers
/// thus never shows the credential.
pub fn hide_authorization(text: &str) -> String {
    // ASCII lowering keeps every byte where it was, so indices into `lower` fit `text`.
    let lower = text.to_ascii_lowercase();
    let mut out = String::with_capacity(text.len());
    let mut at = 0;
    while let Some((start, word)) = next_marker(&lower, at) {
        let mut value = start + word.len();
        let separators = leading(&text[value..], |c| {
            matches!(c, ' ' | ':' | '=' | '"' | '\'')
        });
        let assigned = separators.contains([':', '=']);
        value += separators.len();
        let min = if word == "authorization" {
            if !assigned {
                out.push_str(&text[at..value]);
                at = value;
                continue;
            }
            let scheme = leading(&text[value..], |c| c.is_ascii_alphabetic());
            if !scheme.is_empty() && text[value + scheme.len()..].starts_with(' ') {
                value += scheme.len() + leading(&text[value + scheme.len()..], |c| c == ' ').len();
            }
            1
        } else {
            MIN_BEARER_TOKEN
        };
        let token = leading(&text[value..], |c| {
            !c.is_whitespace() && !matches!(c, '"' | '\'' | ',' | ';' | '}' | ')' | '\\')
        });
        out.push_str(&text[at..value]);
        at = value;
        if token.chars().count() >= min {
            out.push_str(HIDDEN);
            at += token.len();
        }
    }
    out.push_str(&text[at..]);
    out
}

/// The first `authorization` or `bearer` in `lower` from `from` that starts a word.
fn next_marker(lower: &str, from: usize) -> Option<(usize, &'static str)> {
    ["authorization", "bearer"]
        .into_iter()
        .filter_map(|word| {
            let mut search = from;
            while let Some(i) = lower[search..].find(word) {
                let start = search + i;
                let starts_word = lower[..start]
                    .chars()
                    .next_back()
                    .is_none_or(|c| !c.is_alphanumeric());
                if starts_word {
                    return Some((start, word));
                }
                search = start + word.len();
            }
            None
        })
        .min()
}

/// The longest beginning of `text` whose characters all pass `keep`.
fn leading(text: &str, keep: impl Fn(char) -> bool) -> &str {
    let end = text.find(|c| !keep(c)).unwrap_or(text.len());
    &text[..end]
}

#[cfg(test)]
mod tests {
    use super::*;

    const VALUE: &str = "test-token-not-a-secret";

    #[test]
    fn a_server_text_becomes_one_short_line() {
        assert_eq!(server_words("a\nb\t c\r\n"), "a b c");
        assert_eq!(server_words(""), "");
        let long = "x".repeat(MAX_WORDS + 50);
        let cut = server_words(&long);
        assert_eq!(cut.chars().count(), MAX_WORDS + 1);
        assert!(cut.ends_with('…'));
        let exact = "y".repeat(MAX_WORDS);
        assert_eq!(server_words(&exact), exact);
    }

    #[test]
    fn an_echoed_authorization_header_loses_its_value_but_keeps_its_scheme() {
        for text in [
            format!("Authorization: Bearer {VALUE}"),
            format!("authorization={VALUE}"),
            format!("{{\"Authorization\": \"Bearer {VALUE}\"}}"),
        ] {
            let shown = hide_authorization(&text);
            assert!(!shown.contains(VALUE), "the value was left in");
            assert!(shown.contains(HIDDEN), "nothing marks the hidden value");
        }
        assert!(hide_authorization(&format!("Authorization: Bearer {VALUE}")).contains("Bearer "));
    }

    #[test]
    fn a_bare_bearer_hides_a_long_word_only() {
        let shown = hide_authorization(&format!("sent Bearer {VALUE} twice"));
        assert!(!shown.contains(VALUE) && shown.ends_with(" twice"));
        assert_eq!(
            hide_authorization("a bearer token is needed"),
            "a bearer token is needed"
        );
        assert_eq!(hide_authorization("Bearer short"), "Bearer short");
    }

    #[test]
    fn a_word_that_only_contains_a_marker_is_left_alone() {
        let text = "the unauthorization of debearer xbearer 12345678901";
        assert_eq!(hide_authorization(text), text);
        // `Authorization` with no `:` or `=` is prose.
        assert_eq!(
            hide_authorization("Authorization is required"),
            "Authorization is required"
        );
        assert_eq!(hide_authorization("no marker here"), "no marker here");
    }

    #[test]
    fn several_values_in_one_text_are_all_hidden() {
        let text = format!("Authorization: {VALUE}; again Bearer {VALUE}!");
        let shown = hide_authorization(&text);
        assert!(!shown.contains(VALUE), "a value was left in");
        assert_eq!(shown.matches(HIDDEN).count(), 2);
    }
}
