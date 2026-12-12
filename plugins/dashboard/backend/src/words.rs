//! The words the Dashboard's backend shows the person: the group heading of its Ctrl K results
//! (wiki: UI component guidelines › Text: i18n). Picked by the `locale` the shell sends (BCP 47);
//! a language without its own words falls back to English, as Files does. English only today: a
//! translation is one more [`Words`] and one more entry in `CATALOGUES`.

/// The words of the Ctrl K provider.
pub struct Words {
    /// The heading of the dashboards' result group.
    pub dashboards_group: &'static str,
}

const EN: Words = Words {
    dashboards_group: "Dashboards",
};

/// The Dashboard's words by language: `("fr", &FR)` for a translation.
const CATALOGUES: &[(&str, &Words)] = &[("en", &EN)];

/// The words for `locale`; English for a language with no words of its own.
pub fn words(locale: Option<&str>) -> &'static Words {
    let lang = locale.and_then(|l| l.split(['-', '_']).next()).map(|l| l.trim().to_ascii_lowercase());
    CATALOGUES.iter().find(|(l, _)| Some(*l) == lang.as_deref()).map_or(&EN, |(_, w)| w)
}

#[cfg(test)]
mod tests {
    use super::words;

    #[test]
    fn picks_the_language_of_the_tag_and_falls_back_to_english() {
        assert_eq!(words(Some("en-GB")).dashboards_group, "Dashboards");
        assert_eq!(words(Some("xx")).dashboards_group, "Dashboards");
        assert_eq!(words(None).dashboards_group, "Dashboards");
    }
}
