//! A link's id and the rules that keep it apart from Papote's own names and from plugins (wiki:
//! External MCP servers › Names).
//!
//! A link id is the first part of its tools' names (`acme.search`, `acme__search` on the wire),
//! the same place a plugin's id holds in a plugin tool's, so the two share one namespace: an id
//! Papote reserves, or one a plugin has, would let a link answer calls meant for the core or
//! for that plugin.

use crate::plugin::names::{MAX_PLUGIN_ID, PluginId, RESERVED_IDS};
use serde::{Deserialize, Serialize};
use std::fmt;
use ts_rs::TS;

/// Longest link id: a plugin id's, so `<link>__<tool>` fits the wire's 64 characters.
pub const MAX_LINK_ID: usize = MAX_PLUGIN_ID;

/// The owner of every link's secrets (`secret:mcp/<id>.token`). Reserved as a plugin id
/// ([`RESERVED_IDS`]), so no plugin can declare or read them.
pub const LINK_OWNER: &str = "mcp";

/// The shell serves the add form at `/settings/mcp/add` and a link's page at
/// `/settings/mcp/<id>`: a link called `add` could not be reached, so the id is refused (as a
/// reserved one, though a plugin may still be called `add`).
const ADD_PAGE: &str = "add";

/// A link's id: `[a-z][a-z0-9-]{0,23}`, not one Papote reserves. A subset of a plugin id
/// (which allows `_` as well), so every link id is also a valid [`PluginId`] and the engine
/// splits `<link>.<tool>` as it splits a plugin tool's name. Whether a found plugin has the
/// same id is checked apart ([`check_new_link_id`]): it needs the list of found plugins.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, TS)]
#[ts(export)]
pub struct LinkId(String);

impl LinkId {
    /// Checks the characters, the length and the reserved ids.
    pub fn parse(id: &str) -> Result<Self, String> {
        let mut chars = id.chars();
        let shape = id.len() <= MAX_LINK_ID
            && chars.next().is_some_and(|c| c.is_ascii_lowercase())
            && chars.all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-');
        if !shape {
            return Err(format!(
                "link id {id:?} must be 1 to {MAX_LINK_ID} lowercase letters, digits and '-', \
                 starting with a letter"
            ));
        }
        if RESERVED_IDS.contains(&id) || id == ADD_PAGE {
            return Err(format!("link id {id:?} is reserved for Papote"));
        }
        Ok(Self(id.to_owned()))
    }

    /// The id as text.
    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// The plugin id it would be: always valid, since a link id is a subset of one. Used to
    /// compare with plugins, never to call one.
    pub fn as_plugin_id(&self) -> Option<PluginId> {
        PluginId::parse(&self.0).ok()
    }
}

impl fmt::Display for LinkId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl<'de> Deserialize<'de> for LinkId {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let s = String::deserialize(d)?;
        Self::parse(&s).map_err(serde::de::Error::custom)
    }
}

/// The secrets a link may keep, each under its own key of the owner [`LINK_OWNER`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LinkSecret {
    /// The bearer token (`auth: bearer`).
    Token,
    /// The custom header's value (`auth: header`).
    Header,
    /// The OAuth tokens and what refreshing them needs (`auth: oauth`).
    OAuth,
}

impl LinkSecret {
    /// All three, so removing a link removes each.
    pub const ALL: [LinkSecret; 3] = [Self::Token, Self::Header, Self::OAuth];

    /// `<id>.token`: the secret's id within the owner `mcp`, as `secret:mcp/<id>.token` names it.
    pub fn id_for(self, link: &LinkId) -> String {
        let what = match self {
            Self::Token => "token",
            Self::Header => "header",
            Self::OAuth => "oauth",
        };
        format!("{link}.{what}")
    }
}

/// Whether `id` may name a **new** link: no plugin Papote has found (installed or not) has it.
/// `found` are the found plugins' ids. The error is the words shown under the id field, and the
/// `papote.link_mcp` error (`id taken by a plugin: <id>`).
pub fn check_new_link_id<'a>(
    id: &LinkId,
    mut found: impl Iterator<Item = &'a PluginId>,
) -> Result<(), String> {
    if found.any(|p| p.as_str() == id.as_str()) {
        return Err(format!("id taken by a plugin: {id}"));
    }
    Ok(())
}

/// Whether `link` may be turned on in a workspace where `added` are the plugins added: refused,
/// naming the plugin, when one of them has its id.
pub fn check_enable_link<'a>(
    link: &LinkId,
    mut added: impl Iterator<Item = &'a PluginId>,
) -> Result<(), String> {
    if added.any(|p| p.as_str() == link.as_str()) {
        return Err(format!(
            "the plugin {link} is added to this workspace: a link of the same id cannot be on \
             beside it"
        ));
    }
    Ok(())
}

/// Whether `plugin` may be added to a workspace where `links_on` are the links on: refused,
/// naming the link, when one of them has its id.
pub fn check_add_plugin<'a>(
    plugin: &PluginId,
    mut links_on: impl Iterator<Item = &'a LinkId>,
) -> Result<(), String> {
    if links_on.any(|l| l.as_str() == plugin.as_str()) {
        return Err(format!(
            "the MCP link {plugin} is on in this workspace: a plugin of the same id cannot be \
             added beside it"
        ));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn link_ids() {
        for good in ["a", "acme", "acme-search", "x1", &"a".repeat(24)] {
            let id = LinkId::parse(good).unwrap();
            assert_eq!(id.as_plugin_id().unwrap().as_str(), good, "a plugin id too");
        }
        let bad = [
            "",
            "1acme",
            "-acme",
            "Acme",
            "a_b",
            "a__b",
            "a.b",
            "é",
            &"a".repeat(25),
        ];
        for bad in bad {
            assert!(LinkId::parse(bad).is_err(), "{bad}");
        }
        for reserved in ["papote", "shell", "conversation", "own", "mcp", "add"] {
            let e = LinkId::parse(reserved).unwrap_err();
            assert!(e.contains("reserved"), "{e}");
        }
        assert!(serde_json::from_str::<LinkId>("\"mcp\"").is_err());
        assert_eq!(
            serde_json::from_str::<LinkId>("\"acme\"").unwrap().as_str(),
            "acme"
        );
    }

    #[test]
    fn the_mcp_owner_is_no_plugins() {
        assert!(PluginId::parse(LINK_OWNER).is_err());
        let acme = LinkId::parse("acme").unwrap();
        let ids: Vec<_> = LinkSecret::ALL.iter().map(|s| s.id_for(&acme)).collect();
        assert_eq!(ids, ["acme.token", "acme.header", "acme.oauth"]);
    }

    #[test]
    fn a_link_and_a_plugin_never_share_an_id() {
        let git = PluginId::parse("git").unwrap();
        let other = PluginId::parse("wiki").unwrap();
        let link = LinkId::parse("git").unwrap();
        let e = check_new_link_id(&link, [&other, &git].into_iter()).unwrap_err();
        assert_eq!(e, "id taken by a plugin: git");
        assert!(check_new_link_id(&link, [&other].into_iter()).is_ok());
        assert!(
            check_enable_link(&link, [&git].into_iter())
                .unwrap_err()
                .contains("plugin git")
        );
        assert!(check_enable_link(&link, std::iter::empty()).is_ok());
        assert!(
            check_add_plugin(&git, [&link].into_iter())
                .unwrap_err()
                .contains("MCP link git")
        );
        assert!(check_add_plugin(&other, [&link].into_iter()).is_ok());
    }
}
