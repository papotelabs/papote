//! The words the Dashboard's backend shows the person: the group heading of its Ctrl K results
//! and the line under each (wiki: UI component guidelines › Text: i18n). Picked by the `locale`
//! the shell sends (BCP 47); a language without its own words falls back to English, as Files
//! does. English only today: a translation is one more [`Words`] and one more entry in
//! `CATALOGUES`.

/// The words of the Ctrl K provider.
pub struct Words {
    /// The heading of the dashboards' result group.
    pub dashboards_group: &'static str,
    /// Under a dashboard with no panel.
    pub no_panels: &'static str,
    /// Under a dashboard with one panel.
    pub one_panel: &'static str,
    /// Under a dashboard with `{count}` panels, two or more.
    pub panels: &'static str,
}

impl Words {
    /// How many panels a dashboard holds, as the line under its result.
    pub fn panels(&self, count: usize) -> String {
        match count {
            0 => self.no_panels.to_owned(),
            1 => self.one_panel.to_owned(),
            n => self.panels.replace("{count}", &n.to_string()),
        }
    }
}

const EN: Words = Words {
    dashboards_group: "Dashboards",
    no_panels: "No panels",
    one_panel: "1 panel",
    panels: "{count} panels",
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

    #[test]
    fn counts_the_panels_of_a_dashboard() {
        let w = words(Some("en"));
        assert_eq!([w.panels(0), w.panels(1), w.panels(12)], ["No panels", "1 panel", "12 panels"]);
    }
}
