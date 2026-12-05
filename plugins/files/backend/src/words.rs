//! The words Files' backend shows the person: the rows of its Ctrl K provider (wiki: UI component
//! guidelines › Text: i18n). Picked by the `locale` the shell sends (BCP 47); a language without
//! its own words falls back to English. Files has only English today: a translation is one more
//! [`Words`] and one more entry in `CATALOGUES`. Each template holds its own quotes and word
//! order. No row has a number or a plural yet (the counts of decision 18 are not computed); a
//! number the shell shows (`more`) is the shell's to format.

/// The palette's words. `{query}` and `{name}` are filled by [`fill`].
pub struct Words {
    /// The heading of the file names' group.
    pub files_group: &'static str,
    /// The heading of decision 18's text-search group.
    pub search_group: &'static str,
    /// Find the query in the open file named `{name}`.
    pub find_in: &'static str,
    /// Search the query in all files.
    pub search_all: &'static str,
}

const EN: Words = Words {
    files_group: "Files",
    search_group: "Search",
    find_in: "Find \u{201c}{query}\u{201d} in {name}",
    search_all: "Search \u{201c}{query}\u{201d} in all files",
};

/// The language of a BCP 47 tag, lower-cased: `fr` for `fr-FR`; `None` when absent or empty.
pub fn language(locale: Option<&str>) -> Option<String> {
    let lang = locale?.split(['-', '_']).next()?.trim().to_ascii_lowercase();
    (!lang.is_empty()).then_some(lang)
}

/// Files' words by language. A translation is one more entry: `("fr", &FR)`.
const CATALOGUES: &[(&str, &Words)] = &[("en", &EN)];

/// The words for `locale`; English for a language Files has no words in.
pub fn words(locale: Option<&str>) -> &'static Words {
    let lang = language(locale);
    CATALOGUES.iter().find(|(l, _)| Some(*l) == lang.as_deref()).map_or(&EN, |(_, w)| w)
}

/// `template` with each `{key}` replaced by its value, in one pass: a value holding `{name}` is
/// left as typed.
pub fn fill(template: &str, values: &[(&str, &str)]) -> String {
    let mut out = String::with_capacity(template.len());
    let mut rest = template;
    while let Some(open) = rest.find('{') {
        out.push_str(&rest[..open]);
        let after = &rest[open + 1..];
        let hit = after
            .find('}')
            .and_then(|close| values.iter().find(|(k, _)| *k == &after[..close]).map(|(_, v)| (close, *v)));
        match hit {
            Some((close, value)) => {
                out.push_str(value);
                rest = &after[close + 1..];
            }
            None => {
                out.push('{');
                rest = after;
            }
        }
    }
    out.push_str(rest);
    out
}
