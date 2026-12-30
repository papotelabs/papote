//! A plugin's Granted and Blocked lists as its settings page shows them (wiki: Permissions and
//! approval levels › 8, *What it may touch*): each item with the sentence that says what it lets
//! happen, its size from the Risk sizes table, and where a granted item came from. Read with
//! `plugin.permissions`. Papote itself has no lists: its tools are judged by the workspace's
//! approval level alone.

use crate::permission_items::request::Request;
use crate::permission_items::{Item, Kind, RiskSizes, Size};
use crate::plugin::added::PluginGrant;
use crate::plugin::grant_items::GrantOrigin;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

/// One item of a list.
#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct PermissionRow {
    /// The item as written (`network:https://quay.io`): what a change names it by.
    pub item: String,
    /// What it lets happen, in a sentence ("Connects to quay.io").
    pub says: String,
    /// Its size in the Risk sizes table.
    pub size: Size,
    /// Where a granted item came from; absent for a blocked one.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub origin: Option<GrantOrigin>,
    /// Where a granted program runs from, when it was found; absent for any other item.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub path: Option<String>,
}

/// An owner's two lists.
#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct PermissionsView {
    /// What it may reach with no card, in the order granted.
    pub granted: Vec<PermissionRow>,
    /// What the person said **Never** to: refused at once, with no card.
    pub blocked: Vec<PermissionRow>,
    /// What the plugin's manifest asks for and the grant no longer holds (a **Remove**d item), so
    /// the page can offer **Grant again**; absent when there is none.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    #[ts(as = "Option<Vec<PermissionRow>>", optional)]
    pub available: Vec<PermissionRow>,
}

/// The requests of a manifest (`requests`, which keep a glob such as `program:git*` that its
/// `permissions` block cannot say) whose item `grant` neither holds nor blocks, and that a
/// person can grant again: an account is granted with its scopes, through its own card, so it
/// is left out.
pub fn regrantable<'a>(grant: &PluginGrant, requests: &'a [Request]) -> Vec<&'a Request> {
    let held = grant.granted_items();
    let blocked = grant.blocked_items();
    requests
        .iter()
        .filter(|r| {
            r.item.kind() != Kind::Account && !held.contains(&r.item) && !blocked.contains(&r.item)
        })
        .collect()
}

fn row(
    item: &Item,
    sizes: &RiskSizes,
    origin: Option<GrantOrigin>,
    path: Option<String>,
) -> PermissionRow {
    PermissionRow {
        item: item.to_string(),
        says: item.words(),
        size: sizes.size_of(item),
        origin,
        path,
    }
}

/// The lists of a plugin's grant: its Granted items with their origin and, for a program, where it
/// was found; its Blocked items.
pub fn of_grant(grant: &PluginGrant, sizes: &RiskSizes) -> PermissionsView {
    of_grant_with(grant, None, sizes)
}

/// [`of_grant`], with what the plugin's manifest `requests` and the grant lacks as `available`
/// (nothing when the manifest is not found).
pub fn of_grant_with(
    grant: &PluginGrant,
    requests: Option<&[Request]>,
    sizes: &RiskSizes,
) -> PermissionsView {
    PermissionsView {
        available: requests
            .map(|r| regrantable(grant, r))
            .unwrap_or_default()
            .iter()
            .map(|r| row(&r.item, sizes, None, None))
            .collect(),
        granted: grant
            .granted_items()
            .iter()
            .map(|item| {
                let path = (item.kind() == crate::permission_items::Kind::Program)
                    .then(|| grant.program_paths.get(item.target()))
                    .flatten()
                    .map(|p| p.to_string_lossy().into_owned());
                row(item, sizes, Some(grant.origin_of(item)), path)
            })
            .collect(),
        blocked: grant
            .blocked_items()
            .iter()
            .map(|item| row(item, sizes, None, None))
            .collect(),
    }
}

/// A change of a plugin's lists from its page: items named as written, each of them in the list
/// it is taken from (a `grant` one, in the manifest's asks). All of it applies or none.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[ts(export)]
pub struct ItemsChange {
    /// Items to take out of Granted (**Remove**).
    #[serde(default)]
    #[ts(as = "Option<Vec<String>>", optional)]
    pub remove: Vec<String>,
    /// Items to add to Blocked (**Block**): they leave Granted when they are in it.
    #[serde(default)]
    #[ts(as = "Option<Vec<String>>", optional)]
    pub block: Vec<String>,
    /// Items to take out of Blocked (**Unblock**).
    #[serde(default)]
    #[ts(as = "Option<Vec<String>>", optional)]
    pub unblock: Vec<String>,
    /// Items to put back in Granted (**Grant again**): only ones the plugin's manifest asks for.
    #[serde(default)]
    #[ts(as = "Option<Vec<String>>", optional)]
    pub grant: Vec<String>,
}

#[cfg(test)]
#[allow(clippy::unwrap_used)] // a broken test setup panics: that is a failing test
mod tests {
    use super::*;
    use crate::plugin::manifest::BackendKind;
    use crate::plugin::names::PluginId;
    use crate::plugin::permissions::Permissions;
    use crate::time::Timestamp;
    use std::collections::BTreeMap;
    use std::path::PathBuf;

    fn grant() -> PluginGrant {
        PluginGrant {
            plugin: PluginId::parse("docker").unwrap(),
            version: "1.0.0".into(),
            permissions: Permissions::default(),
            program_paths: BTreeMap::from([(
                "docker".to_owned(),
                PathBuf::from("/usr/bin/docker"),
            )]),
            program_checks: Vec::new(),
            backend: BackendKind::Wasm,
            component_sha256: Some("00".into()),
            pins_updates: true,
            added_at: Timestamp(0),
            allowed_tools: Default::default(),
            items: Default::default(),
            power: false,
            place: None,
        }
    }

    #[test]
    fn a_row_has_its_words_size_origin_and_path() {
        let item = |t: &str| Item::parse(t).unwrap();
        let mut g = grant();
        g.grant_item(item("program:docker"));
        g.grant_item_by(
            item("network:https://quay.io"),
            GrantOrigin::Level {
                level: "never".into(),
                conversation: None,
            },
        );
        g.block_item(item("network:https://evil.example"));
        let v = of_grant(&g, &RiskSizes::shipped());
        assert_eq!(v.granted[0].item, "program:docker");
        assert_eq!(v.granted[0].size, Size::Large);
        assert_eq!(v.granted[0].origin, Some(GrantOrigin::Person));
        assert_eq!(v.granted[0].path.as_deref(), Some("/usr/bin/docker"));
        assert_eq!(v.granted[1].size, Size::Small);
        assert!(matches!(
            v.granted[1].origin,
            Some(GrantOrigin::Level { .. })
        ));
        assert!(
            v.granted[1].says.contains("quay.io"),
            "{}",
            v.granted[1].says
        );
        assert_eq!(v.blocked[0].item, "network:https://evil.example");
        assert_eq!(v.blocked[0].origin, None);
    }
}
