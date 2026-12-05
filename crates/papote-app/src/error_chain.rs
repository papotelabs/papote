//! Error text for people and for the log. A `Display` of a wrapped error often names only the
//! outer step ("error sending request for url (…)"); the reason ("connection refused") sits
//! down the `source()` chain.

use std::error::Error;

/// The error's own text, then its innermost cause after a colon when that differs, so a
/// status line says why without printing every layer: `outer: innermost`.
pub fn with_cause(error: &dyn Error) -> String {
    let outer = error.to_string();
    let mut innermost: &dyn Error = error;
    while let Some(next) = innermost.source() {
        innermost = next;
    }
    let cause = innermost.to_string();
    if cause.is_empty() || outer.contains(&cause) {
        outer
    } else {
        format!("{outer}: {cause}")
    }
}

/// Every layer of the chain, outermost first, joined by `: ` and skipping a layer whose text
/// the one above already holds. For the log, where nothing should be hidden.
pub fn full_chain(error: &dyn Error) -> String {
    let mut text = error.to_string();
    let mut layer = error.source();
    while let Some(e) = layer {
        let part = e.to_string();
        if !part.is_empty() && !text.contains(&part) {
            text.push_str(": ");
            text.push_str(&part);
        }
        layer = e.source();
    }
    text
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fmt;

    #[derive(Debug)]
    struct Layer(&'static str, Option<Box<Layer>>);

    impl fmt::Display for Layer {
        fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
            f.write_str(self.0)
        }
    }

    impl Error for Layer {
        fn source(&self) -> Option<&(dyn Error + 'static)> {
            self.1.as_deref().map(|e| e as &(dyn Error + 'static))
        }
    }

    fn chain() -> Layer {
        Layer(
            "error sending request",
            Some(Box::new(Layer(
                "client error (Connect)",
                Some(Box::new(Layer("connection refused (os error 10061)", None))),
            ))),
        )
    }

    #[test]
    fn appends_the_innermost_cause() {
        assert_eq!(
            with_cause(&chain()),
            "error sending request: connection refused (os error 10061)"
        );
    }

    #[test]
    fn an_error_without_a_source_is_unchanged() {
        assert_eq!(with_cause(&Layer("plain", None)), "plain");
    }

    #[test]
    fn a_cause_the_outer_text_already_says_is_not_repeated() {
        let same = Layer("boom", Some(Box::new(Layer("boom", None))));
        assert_eq!(with_cause(&same), "boom");
    }

    #[test]
    fn the_full_chain_keeps_every_layer() {
        assert_eq!(
            full_chain(&chain()),
            "error sending request: client error (Connect): connection refused (os error 10061)"
        );
    }
}
