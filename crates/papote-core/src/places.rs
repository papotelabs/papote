//! The shell's own places (wiki: Show links, The shell's first places): the pages and elements of
//! Papote's interface a person asks for, which `papote.find_place` offers as `show:` links. One
//! data file, `places.json`, shipped in the core; the shell reads the same file in a test that
//! checks each anchor is still drawn, so a renamed element fails a test instead of leaving a
//! dead link.

use crate::ids::WorkspaceSlug;
use crate::show_link::SHOW_PREFIX;
use serde::Deserialize;
use std::sync::LazyLock;

/// The table as shipped.
const PLACES_JSON: &str = include_str!("places.json");

/// Where a route takes the workspace's slug.
pub const WS_PLACEHOLDER: &str = "{ws}";

/// One place of the shell. Read strictly, so a typo in the table fails its test.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ShellPlace {
    /// Stable id, `shell.<page>.<anchor>` (`shell.<page>` for a page alone).
    pub id: String,
    /// What the place is called, in English.
    pub title: String,
    /// What is in it, and what to press next when it only opens something.
    pub description: String,
    /// The breadcrumb the person reads (`Settings › Agents`).
    #[serde(rename = "where")]
    pub where_: String,
    /// The in-app route, with [`WS_PLACEHOLDER`] where the workspace's slug goes.
    pub route: String,
    /// The element to ring; absent for a place that is a whole page.
    #[serde(default)]
    pub anchor: Option<String>,
}

static SHELL_PLACES: LazyLock<Vec<ShellPlace>> =
    // A table that does not parse lists nothing; its test fails first.
    LazyLock::new(|| serde_json::from_str(PLACES_JSON).unwrap_or_default());

/// The shell's places, in table order.
pub fn shell_places() -> &'static [ShellPlace] {
    &SHELL_PLACES
}

impl ShellPlace {
    /// Whether its route names the workspace, so it is not offered outside one.
    pub fn needs_workspace(&self) -> bool {
        self.route.contains(WS_PLACEHOLDER)
    }

    /// Its `show:` link in `workspace` (the slug written for [`WS_PLACEHOLDER`]); `None` when
    /// the route needs a workspace and there is none.
    pub fn link(&self, workspace: Option<&WorkspaceSlug>) -> Option<String> {
        let route = match workspace {
            Some(ws) => self.route.replace(WS_PLACEHOLDER, ws.as_str()),
            None if self.needs_workspace() => return None,
            None => self.route.clone(),
        };
        Some(match &self.anchor {
            Some(anchor) => format!("{SHOW_PREFIX}{route}#{anchor}"),
            None => format!("{SHOW_PREFIX}{route}"),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::plugin::tab_places::{PLACE_DESCRIPTION_MAX, PLACE_TITLE_MAX};
    use crate::show_link::{is_anchor, parse_show};
    use std::collections::BTreeSet;

    #[test]
    fn the_table_parses_with_unique_ids_valid_routes_and_anchors() {
        let parsed: Vec<ShellPlace> =
            serde_json::from_str(PLACES_JSON).unwrap_or_else(|e| panic!("places.json: {e}"));
        assert_eq!(parsed.len(), shell_places().len());
        assert!(!parsed.is_empty());
        let ws = WorkspaceSlug::parse("dev").unwrap_or_else(|e| panic!("{e}"));
        let mut ids = BTreeSet::new();
        for p in &parsed {
            assert!(ids.insert(p.id.as_str()), "{} appears twice", p.id);
            assert!(p.id.starts_with("shell."), "{}", p.id);
            for (field, text, max) in [
                ("title", &p.title, PLACE_TITLE_MAX),
                ("description", &p.description, PLACE_DESCRIPTION_MAX),
                ("where", &p.where_, PLACE_TITLE_MAX),
            ] {
                assert!(!text.trim().is_empty(), "{}: no {field}", p.id);
                assert!(text.chars().count() <= max, "{}: {field} too long", p.id);
                assert!(!text.chars().any(char::is_control), "{}: {field}", p.id);
            }
            if let Some(anchor) = &p.anchor {
                assert!(is_anchor(anchor), "{}: anchor {anchor:?}", p.id);
                assert!(p.id.ends_with(&format!(".{anchor}")), "{}", p.id);
            }
            let link = p.link(Some(&ws)).unwrap_or_default();
            let parts = parse_show(&link).unwrap_or_else(|e| panic!("{}: {link}: {e}", p.id));
            assert!(!parts.route.contains(WS_PLACEHOLDER), "{link}");
            assert_eq!(parts.anchor, p.anchor.as_deref());
        }
    }

    #[test]
    fn a_place_outside_a_workspace_needs_a_route_without_one() {
        let home = shell_places()
            .iter()
            .find(|p| p.id == "shell.home.home-prompt");
        assert_eq!(
            home.and_then(|p| p.link(None)).as_deref(),
            Some("show:/#home-prompt")
        );
        let levels = shell_places()
            .iter()
            .find(|p| p.id == "shell.settings-agents.approval-levels");
        assert_eq!(levels.and_then(|p| p.link(None)), None);
        let ws = WorkspaceSlug::parse("dev").ok();
        assert_eq!(
            levels.and_then(|p| p.link(ws.as_ref())).as_deref(),
            Some("show:/settings/security/approval-levels?ws=dev#approval-levels")
        );
        let page = shell_places().iter().find(|p| p.id == "shell.settings-mcp");
        assert_eq!(
            page.and_then(|p| p.link(ws.as_ref())).as_deref(),
            Some("show:/settings/experimental/mcp-servers?ws=dev")
        );
    }
}
