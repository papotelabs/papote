//! The slug a new workspace gets from its name (`workspace.create`): lowercase ASCII letters,
//! digits and `-`, as [`WorkspaceSlug`] requires and the URL format says (`/w/<slug>`).
//!
//! Accented Latin letters lose their accent (`Café` → `cafe`), combining marks are dropped
//! (`İstanbul` → `istanbul`), every other run of characters that is not a letter or digit
//! becomes one `-`, and the result is cut to 64 characters. A name that leaves nothing (only punctuation, or a script with no Latin letters) gets `workspace`.
//! The slug never changes after creation: a rename changes the name only.

use crate::ids::{InvalidSlug, WorkspaceSlug};

/// The longest slug [`WorkspaceSlug::parse`] accepts.
const MAX_LEN: usize = 64;

/// What a name that leaves no letter or digit becomes.
const FALLBACK: &str = "workspace";

/// The slug `name` derives, before it is made unique ([`numbered`]). Never an error in
/// practice: the text built is always a valid slug; the `Result` keeps that check honest.
pub fn slug_of(name: &str) -> Result<WorkspaceSlug, InvalidSlug> {
    slug_or(name, FALLBACK)
}

/// [`slug_of`] with `fallback` for a name that leaves no letter or digit, for a caller whose
/// things are not workspaces (a source becomes `source`). `fallback` must be a valid slug.
pub fn slug_or(name: &str, fallback: &str) -> Result<WorkspaceSlug, InvalidSlug> {
    let mut text = String::new();
    for c in name.chars().flat_map(char::to_lowercase) {
        // A combining mark belongs to the letter before it (`İ` lowercases to `i` and U+0307;
        // a decomposed `é` is `e` and U+0301): it is dropped, as an accent is.
        if ('\u{300}'..='\u{36F}').contains(&c) {
            continue;
        }
        match fold(c) {
            Some(letters) => text.push_str(letters),
            None if !text.is_empty() && !text.ends_with('-') => text.push('-'),
            None => {}
        }
    }
    WorkspaceSlug::parse(&finish(&text, MAX_LEN).unwrap_or_else(|| fallback.to_owned()))
}

/// The `n`th slug to try for `base`: `base` itself for 1, else `base-n`, `base` cut so the
/// whole stays within 64 characters.
pub fn numbered(base: &WorkspaceSlug, n: u32) -> Result<WorkspaceSlug, InvalidSlug> {
    if n <= 1 {
        return Ok(base.clone());
    }
    let suffix = format!("-{n}");
    let room = MAX_LEN.saturating_sub(suffix.len());
    let head = finish(base.as_str(), room).unwrap_or_else(|| FALLBACK.to_owned());
    WorkspaceSlug::parse(&format!("{head}{suffix}"))
}

/// `text` cut to `max` bytes (all ASCII here) without a trailing `-`; `None` when empty.
fn finish(text: &str, max: usize) -> Option<String> {
    let cut = &text[..text.len().min(max)];
    let trimmed = cut.trim_matches('-');
    (!trimmed.is_empty()).then(|| trimmed.to_owned())
}

/// A lowercase character as slug letters: itself for ASCII letters and digits, its base letters
/// for the accented Latin ones, `None` for anything else (a separator).
fn fold(c: char) -> Option<&'static str> {
    const ASCII: &str = "abcdefghijklmnopqrstuvwxyz0123456789";
    if c.is_ascii_alphanumeric() {
        let i = ASCII.find(c)?;
        return ASCII.get(i..i + 1);
    }
    let base = match c {
        'à' | 'á' | 'â' | 'ã' | 'ä' | 'å' | 'ā' | 'ă' | 'ą' => "a",
        'æ' => "ae",
        'ç' | 'ć' | 'č' | 'ĉ' | 'ċ' => "c",
        'ď' | 'đ' | 'ð' => "d",
        'è' | 'é' | 'ê' | 'ë' | 'ē' | 'ĕ' | 'ė' | 'ę' | 'ě' => "e",
        'ĝ' | 'ğ' | 'ġ' | 'ģ' => "g",
        'ĥ' | 'ħ' => "h",
        'ì' | 'í' | 'î' | 'ï' | 'ĩ' | 'ī' | 'ĭ' | 'į' | 'ı' => "i",
        'ĵ' => "j",
        'ķ' => "k",
        'ĺ' | 'ļ' | 'ľ' | 'ŀ' | 'ł' => "l",
        'ñ' | 'ń' | 'ņ' | 'ň' => "n",
        'ò' | 'ó' | 'ô' | 'õ' | 'ö' | 'ø' | 'ō' | 'ŏ' | 'ő' => "o",
        'œ' => "oe",
        'ŕ' | 'ŗ' | 'ř' => "r",
        'ś' | 'ŝ' | 'ş' | 'š' | 'ș' => "s",
        'ß' => "ss",
        'ţ' | 'ť' | 'ŧ' | 'ț' => "t",
        'þ' => "th",
        'ù' | 'ú' | 'û' | 'ü' | 'ũ' | 'ū' | 'ŭ' | 'ů' | 'ű' | 'ų' => "u",
        'ŵ' => "w",
        'ý' | 'ÿ' | 'ŷ' => "y",
        'ź' | 'ż' | 'ž' => "z",
        _ => return None,
    };
    Some(base)
}

#[cfg(test)]
mod tests {
    // A failing unwrap is a failing test.
    #![allow(clippy::unwrap_used)]
    use super::*;

    fn of(name: &str) -> String {
        slug_of(name).unwrap().as_str().to_owned()
    }

    #[test]
    fn a_name_becomes_lowercase_words_joined_by_dashes() {
        assert_eq!(of("My Project"), "my-project");
        assert_eq!(of("  Papote -- v2!  "), "papote-v2");
        assert_eq!(of("API_docs/2026"), "api-docs-2026");
    }

    #[test]
    fn accents_are_dropped_and_ligatures_spelled_out() {
        assert_eq!(of("Café Crème"), "cafe-creme");
        assert_eq!(of("Œuvre Straße"), "oeuvre-strasse");
        assert_eq!(of("ÉTÉ"), "ete");
        assert_eq!(of("İstanbul"), "istanbul");
        assert_eq!(of("Cafe\u{301} Cre\u{300}me"), "cafe-creme");
    }

    #[test]
    fn a_name_without_latin_letters_or_digits_gets_the_fallback() {
        assert_eq!(of("日本語"), "workspace");
        assert_eq!(of("!!!"), "workspace");
        assert_eq!(of("日本 2"), "2");
    }

    #[test]
    fn a_long_name_is_cut_to_64_without_a_trailing_dash() {
        let name = format!("{} tail", "a".repeat(63));
        let s = of(&name);
        assert_eq!(s, "a".repeat(63));
        assert_eq!(of(&"b".repeat(100)).len(), 64);
    }

    #[test]
    fn numbered_slugs_add_a_suffix_within_64_characters() {
        let base = slug_of("Dev").unwrap();
        assert_eq!(numbered(&base, 1).unwrap().as_str(), "dev");
        assert_eq!(numbered(&base, 2).unwrap().as_str(), "dev-2");
        assert_eq!(numbered(&base, 13).unwrap().as_str(), "dev-13");
        let long = slug_of(&"x".repeat(64)).unwrap();
        let n = numbered(&long, 10).unwrap();
        assert_eq!(n.as_str().len(), 64);
        assert!(n.as_str().ends_with("x-10"));
    }

    #[test]
    fn a_cut_before_the_suffix_drops_a_dash_left_at_the_end() {
        let base = slug_of(&format!("{}-b", "a".repeat(61))).unwrap();
        assert_eq!(
            numbered(&base, 2).unwrap().as_str(),
            format!("{}-2", "a".repeat(61))
        );
    }
}
