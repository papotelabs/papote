//! Names read through a subscript with a constant key (`fact["pr-number"]`).
//!
//! MiniJinja's `undeclared_variables` follows `.attr` chains only, so a subscript gives it just
//! the namespace. The legacy conversion writes `fact["pr-number"]` for a name `fact.name` cannot
//! spell, so the keys are read here from the engine's own lexer (never from the raw text: a
//! comment, a raw block or plain text holds no token).

use minijinja::machinery::{Token, tokenize};
use minijinja::syntax::SyntaxConfig;
use std::collections::BTreeSet;

/// The `(namespace, key)` pairs of `NS["key"]` lookups in `template`, for each `NS` of
/// `namespaces` that is also in `free` (a top-level name the template does not bind itself).
/// A computed key, or a lookup on a value of something else (`input.fact["x"]`), gives nothing.
pub(super) fn lookups(
    template: &str,
    syntax: SyntaxConfig,
    namespaces: &[&str],
    free: &BTreeSet<&str>,
) -> Vec<(String, String)> {
    let mut found = Vec::new();
    let mut window: Vec<Token<'_>> = Vec::new();
    for token in tokenize(template, false, syntax) {
        // The template parsed already; a lexer error here would only end the scan.
        let Ok((token, _)) = token else { break };
        window.push(token);
        let n = window.len();
        // A template always opens with a token ahead of any name, so five tokens are there.
        if n < 5 {
            continue;
        }
        if let [
            prev,
            Token::Ident(ns),
            Token::BracketOpen,
            key,
            Token::BracketClose,
        ] = &window[n - 5..]
            && !matches!(prev, Token::Dot)
            && namespaces.contains(ns)
            && free.contains(ns)
            && let Some(key) = const_key(key)
        {
            found.push(((*ns).to_owned(), key.to_owned()));
        }
        // Only the last five tokens are ever read.
        if n > 8 {
            window.drain(..n - 5);
        }
    }
    found
}

/// The text of a constant string key.
fn const_key<'a>(token: &'a Token<'_>) -> Option<&'a str> {
    match token {
        Token::Str(s) => Some(s),
        Token::String(s) => Some(s),
        _ => None,
    }
}
