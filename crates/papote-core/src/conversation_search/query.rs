//! What the person typed, as the words to find.

use super::fold::fold;

/// The most characters of a query that are read; the rest is ignored, never refused.
pub const QUERY_MAX_CHARS: usize = 200;

/// A query ready to match: its words folded. Plain text all through: nothing in it is an
/// operator, a quote or a wildcard.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SearchQuery {
    words: Vec<String>,
    phrase: String,
}

impl SearchQuery {
    /// The query of `typed`: its first [`QUERY_MAX_CHARS`] characters, folded ([`fold`]) and
    /// split at white space. `None` when that leaves no word (empty, white space, marks alone):
    /// such a query finds nothing.
    pub fn parse(typed: &str) -> Option<Self> {
        let cut: String = typed.trim().chars().take(QUERY_MAX_CHARS).collect();
        let folded = fold(&cut);
        let typed_words: Vec<&str> = folded.split_whitespace().collect();
        if typed_words.is_empty() {
            return None;
        }
        // A word held in another adds nothing: where the longer is found, so is it.
        let mut words: Vec<String> = Vec::new();
        for (i, word) in typed_words.iter().enumerate() {
            let held = typed_words.iter().enumerate().any(|(j, other)| {
                j != i && other.contains(word) && (other.len() > word.len() || j < i)
            });
            if !held {
                words.push((*word).to_owned());
            }
        }
        Some(Self {
            words,
            phrase: typed_words.join(" "),
        })
    }

    /// The words to find, folded, none empty, none held in another; never empty.
    pub fn words(&self) -> &[String] {
        &self.words
    }

    /// Every word typed, folded, in the order typed, one space between them.
    pub fn phrase(&self) -> &str {
        &self.phrase
    }

    /// Whether every word is in `folded`, a text already folded.
    pub fn matches(&self, folded: &str) -> bool {
        self.words.iter().all(|w| folded.contains(w.as_str()))
    }
}
