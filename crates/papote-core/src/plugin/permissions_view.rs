//! A plugin's (or Papote's) Granted and Blocked lists as the settings pages show them (wiki:
//! Permissions and approval levels › 8, *What it may touch* and *Permissions*): each item with the
//! sentence that says what it lets happen, its size from the Risk sizes table, and where a granted
//! item came from. Read with `plugin.permissions` and `settings.corePermissions`.

use crate::permission_items::{Item, RiskSizes, Size};
use crate::plugin::added::PluginGrant;
use crate::plugin::grant_items::GrantOrigin;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::PathBuf;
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
    /// Where a granted item came from; absent for a blocked one and for Papote's own.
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
    PermissionsView {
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

/// The lists of Papote's own grant: programs (with where each was found) and hosts.
pub fn of_lists(
    granted: &[Item],
    blocked: &[Item],
    paths: &BTreeMap<String, PathBuf>,
    sizes: &RiskSizes,
) -> PermissionsView {
    PermissionsView {
        granted: granted
            .iter()
            .map(|item| {
                let path = (item.kind() == crate::permission_items::Kind::Program)
                    .then(|| paths.get(item.target()))
                    .flatten()
                    .map(|p| p.to_string_lossy().into_owned());
                row(item, sizes, None, path)
            })
            .collect(),
        blocked: blocked.iter().map(|i| row(i, sizes, None, None)).collect(),
    }
}

/// A change of a plugin's lists from its page: items named as written, each of them in the list
/// it is taken from. All of it applies or none.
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
}

#[cfg(test)]
#[allow(clippy::unwrap_used)] // a broken test setup panics: that is a failing test
mod tests {
    use super::*;
    use crate::plugin::manifest::BackendKind;
    use crate::plugin::names::PluginId;
    use crate::plugin::permissions::Permissions;
    use crate::time::Timestamp;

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
            added_at: Timestamp(0),
            allowed_tools: Default::default(),
            items: Default::default(),
            power: false,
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
