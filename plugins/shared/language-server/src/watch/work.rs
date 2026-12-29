//! What the server says it is working on (`$/progress`), for the tray at the end of Papote's
//! status bar: the title and message of the piece of work that reported last, and how far it
//! is when it gives a percentage. Read as the messages pass, like the rest of [`super`].
//!
//! Bounded: at most [`MAX_TITLES`] titles (one per piece of work under way), each text cut at
//! [`TEXT_CHARS`].

use std::collections::BTreeMap;

use serde_json::Value;

use super::Watch;

/// The titles kept at most.
const MAX_TITLES: usize = 64;
/// The longest text kept, in characters.
const TEXT_CHARS: usize = 120;

/// The piece of work that reported last.
#[derive(Debug, Clone, PartialEq)]
struct Latest {
    token: String,
    text: String,
    /// From 0 to 1; None when the server gave no percentage.
    fraction: Option<f64>,
}

/// The pieces of work under way that gave a title, and the one that reported last.
#[derive(Debug, Default)]
pub(super) struct Work {
    titles: BTreeMap<String, String>,
    latest: Option<Latest>,
}

fn cut(text: &str) -> String {
    text.trim().chars().take(TEXT_CHARS).collect()
}

impl Work {
    /// Notes the `$/progress` `value` of the piece of work `token`.
    pub(super) fn note(&mut self, token: &str, value: &Value) {
        let text = |key: &str| value.get(key).and_then(Value::as_str).map(cut).filter(|text| !text.is_empty());
        match value.get("kind").and_then(Value::as_str) {
            Some("begin") => {
                if self.titles.len() < MAX_TITLES || self.titles.contains_key(token) {
                    self.titles.insert(token.to_owned(), text("title").unwrap_or_default());
                }
            }
            Some("report") => {}
            Some("end") => {
                self.titles.remove(token);
                self.latest.take_if(|latest| latest.token == token);
                return;
            }
            _ => return,
        }
        let title = self.titles.get(token).cloned().unwrap_or_default();
        // A report with no message leaves the last one standing (the protocol's rule).
        let last = self.latest.as_ref().filter(|latest| latest.token == token).map(|latest| latest.text.clone());
        let text = match (title.is_empty(), text("message")) {
            (false, Some(message)) => cut(&format!("{title}: {message}")),
            (true, Some(message)) => message,
            (_, None) => last.unwrap_or(title),
        };
        let fraction = value.get("percentage").and_then(Value::as_f64).map(|percent| (percent / 100.0).clamp(0.0, 1.0));
        self.latest = Some(Latest { token: token.to_owned(), text, fraction });
    }
}

impl Watch {
    /// What the tray says while the server is busy: what the work that reported last says of
    /// itself (None when it says nothing) and how far it is (None when not known); None when the
    /// server is not busy.
    pub fn working(&self) -> Option<(Option<String>, Option<f64>)> {
        let seen = self.0.borrow();
        if !(seen.running && seen.busy()) {
            return None;
        }
        let latest = seen.work.latest.as_ref();
        Some((latest.map(|latest| latest.text.clone()).filter(|text| !text.is_empty()), latest.and_then(|latest| latest.fraction)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn said(work: &Work) -> Option<(&str, Option<f64>)> {
        work.latest.as_ref().map(|latest| (latest.text.as_str(), latest.fraction))
    }

    #[test]
    fn the_work_that_reported_last_is_told_with_its_title_message_and_percentage() {
        let mut work = Work::default();
        work.note("index", &json!({ "kind": "begin", "title": "Indexing", "percentage": 0 }));
        assert_eq!(said(&work), Some(("Indexing", Some(0.0))));
        work.note("index", &json!({ "kind": "report", "message": "12/48 (core)", "percentage": 25 }));
        assert_eq!(said(&work), Some(("Indexing: 12/48 (core)", Some(0.25))));
        // No message: the last one stands; no percentage: how far is not known.
        work.note("index", &json!({ "kind": "report" }));
        assert_eq!(said(&work), Some(("Indexing: 12/48 (core)", None)));
        work.note("check", &json!({ "kind": "begin", "title": "cargo check" }));
        assert_eq!(said(&work), Some(("cargo check", None)));
        // The end of another piece of work changes nothing; the end of this one clears it.
        work.note("index", &json!({ "kind": "end" }));
        assert_eq!(said(&work), Some(("cargo check", None)));
        work.note("check", &json!({ "kind": "end" }));
        assert_eq!(said(&work), None);
        assert!(work.titles.is_empty());
    }

    #[test]
    fn what_is_kept_is_bounded_and_odd_values_are_passed_over() {
        let mut work = Work::default();
        for n in 0..MAX_TITLES + 10 {
            work.note(&format!("t{n}"), &json!({ "kind": "begin", "title": "x".repeat(500), "percentage": 250 }));
        }
        assert_eq!(work.titles.len(), MAX_TITLES);
        assert!(work.titles.values().all(|title| title.chars().count() == TEXT_CHARS));
        assert_eq!(work.latest.as_ref().and_then(|latest| latest.fraction), Some(1.0));
        let before = work.latest.clone();
        work.note("t0", &json!({ "kind": "other" }));
        work.note("t0", &json!(null));
        assert_eq!(work.latest, before);
    }
}
