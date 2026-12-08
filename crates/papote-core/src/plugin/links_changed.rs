//! `linksChanged`: a link owner tells the shell that links it resolved may resolve otherwise
//! now (a file created or removed). The plugin sends the notification `linksChanged`
//! `{ schemes?, links? }`; the core checks it against the plugin's own schemes and relays it to
//! the shell as the server notification `link.changed` `{ workspace, plugin, schemes?, links? }`
//! on the connections watching `workspace/<slug>/plugins` (wiki: Core slot handlers, Cache and
//! change).
//!
//! Like `plugin.event`, it is an event, not state: nothing is stored or replayed. The shell
//! drops the cached entries it names and resolves again the links on screen: `links` those
//! entries, `schemes` every entry of those schemes, and with neither, every entry of the
//! plugin. With both, both. The core does not throttle it: the owner promises the pace (Files:
//! at most once every 2 s).

use super::links::scheme_of;
use super::manifest::Manifest;
use super::names::PluginId;
use crate::ids::WorkspaceSlug;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::HashSet;
use ts_rs::TS;

/// The notification a link owner sends.
pub const LINKS_CHANGED: &str = "linksChanged";

/// The server notification that carries it to the shell.
pub const LINK_CHANGED: &str = "link.changed";

/// Most `links` relayed; with more, the event widens to their schemes.
pub const MAX_CHANGED_LINKS: usize = 200;

/// `link.changed` params: which of a plugin's resolved links to forget.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename = "LinkChangedParams")]
pub struct LinksChanged {
    /// The workspace whose process sent it.
    pub workspace: WorkspaceSlug,
    /// The owner that sent it.
    pub plugin: PluginId,
    /// Forget every entry of these schemes, all the plugin's own.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub schemes: Option<Vec<String>>,
    /// Forget these links, as written, each of a scheme the plugin owns.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub links: Option<Vec<String>>,
}

impl LinksChanged {
    /// Reads the params of a `linksChanged` that `manifest`'s plugin sent in `workspace`.
    /// Schemes and links the plugin does not own are dropped; an event left naming nothing it
    /// asked for, or from a plugin that owns no scheme, is refused with the reason to log.
    pub fn from_plugin(
        workspace: &WorkspaceSlug,
        manifest: &Manifest,
        params: Value,
    ) -> Result<Self, String> {
        let own: Vec<&str> = manifest
            .contribute
            .links
            .iter()
            .map(|l| l.scheme.as_str())
            .collect();
        if own.is_empty() {
            return Err("the plugin opens no link scheme".into());
        }
        let params = match params {
            Value::Null => serde_json::Map::new(),
            Value::Object(map) => map,
            _ => return Err("params must be an object".into()),
        };
        let list = |key: &str| -> Result<Option<Vec<String>>, String> {
            match params.get(key) {
                None | Some(Value::Null) => Ok(None),
                Some(v) => serde_json::from_value(v.clone())
                    .map(Some)
                    .map_err(|_| format!("`{key}` must be a list of strings")),
            }
        };
        let asked_schemes = list("schemes")?;
        let asked_links = list("links")?;
        let mut schemes = asked_schemes
            .as_ref()
            .map(|s| once_each(s.iter().filter(|s| own.contains(&s.as_str()))));
        // A link the core could not route (too long, a control character) is never cached.
        let mut links = asked_links.as_ref().map(|l| {
            once_each(
                l.iter()
                    .filter(|l| scheme_of(l).is_ok_and(|s| own.contains(&s))),
            )
        });
        if let Some(over) = links.take_if(|l| l.len() > MAX_CHANGED_LINKS) {
            let wide = schemes.get_or_insert_with(Vec::new);
            for link in &over {
                if let Ok(s) = scheme_of(link)
                    && !wide.iter().any(|w| w == s)
                {
                    wide.push(s.to_owned());
                }
            }
        }
        let asked = asked_schemes.is_some() || asked_links.is_some();
        let kept = schemes.as_ref().is_some_and(|s| !s.is_empty())
            || links.as_ref().is_some_and(|l| !l.is_empty());
        if asked && !kept {
            return Err("it names only schemes and links of other plugins".into());
        }
        Ok(Self {
            workspace: workspace.clone(),
            plugin: manifest.id.clone(),
            schemes: schemes.filter(|s| !s.is_empty()),
            links: links.filter(|l| !l.is_empty()),
        })
    }
}

/// `items` in order, each once.
fn once_each<'a>(items: impl Iterator<Item = &'a String>) -> Vec<String> {
    let mut seen: HashSet<&str> = HashSet::new();
    items.filter(|i| seen.insert(i.as_str())).cloned().collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::plugin::manifest::parse;
    use serde_json::json;

    fn files() -> Manifest {
        let m = json!({ "id": "files", "name": "Files", "version": "1.0.0", "api": 1,
            "backend": { "kind": "wasm", "component": "plugin.wasm" },
            "contribute": { "shell.link": [{ "scheme": "file", "handler": "resolveLinks" }] } });
        parse(&m.to_string()).unwrap()
    }

    fn read(params: Value) -> Result<LinksChanged, String> {
        LinksChanged::from_plugin(&WorkspaceSlug::parse("dev").unwrap(), &files(), params)
    }

    #[test]
    fn a_scheme_change_is_relayed_as_the_shell_reads_it() {
        let event = read(json!({ "schemes": ["file"] })).unwrap();
        assert_eq!(
            serde_json::to_value(&event).unwrap(),
            json!({ "workspace": "dev", "plugin": "files", "schemes": ["file"] })
        );
    }

    #[test]
    fn neither_list_means_everything_of_the_plugin() {
        let event = read(Value::Null).unwrap();
        assert_eq!(event.schemes, None);
        assert_eq!(event.links, None);
        assert!(read(json!({})).is_ok());
    }

    #[test]
    fn other_plugins_schemes_and_links_are_dropped() {
        let event =
            read(json!({ "schemes": ["file", "wiki"], "links": ["file:a.rs", "wiki:Home"] }))
                .unwrap();
        assert_eq!(event.schemes.unwrap(), ["file"]);
        assert_eq!(event.links.unwrap(), ["file:a.rs"]);
        assert!(read(json!({ "schemes": ["wiki"] })).is_err());
        assert!(read(json!({ "links": ["wiki:Home"] })).is_err());
    }

    #[test]
    fn too_many_links_widen_to_their_scheme() {
        let links: Vec<String> = (0..=MAX_CHANGED_LINKS)
            .map(|i| format!("file:{i}"))
            .collect();
        let event = read(json!({ "links": links })).unwrap();
        assert_eq!(event.links, None);
        assert_eq!(event.schemes.unwrap(), ["file"]);
    }

    #[test]
    fn links_the_core_could_not_route_are_dropped_and_repeats_relayed_once() {
        let long = format!("file:{}", "a".repeat(5000));
        let event = read(json!({ "schemes": ["file", "file"],
            "links": ["file:a.rs", long, "file:b\n.rs", "file:a.rs"] }))
        .unwrap();
        assert_eq!(event.schemes.unwrap(), ["file"]);
        assert_eq!(event.links.unwrap(), ["file:a.rs"]);
        assert!(read(json!({ "links": ["file:\u{7}"] })).is_err());
    }

    #[test]
    fn malformed_params_and_schemeless_plugins_are_refused() {
        assert!(read(json!({ "schemes": "file" })).is_err());
        assert!(read(json!(["file"])).is_err());
        let m = json!({ "id": "demo", "name": "Demo", "version": "1.0.0", "api": 1 });
        let demo = parse(&m.to_string()).unwrap();
        let ws = WorkspaceSlug::parse("dev").unwrap();
        assert!(LinksChanged::from_plugin(&ws, &demo, json!({})).is_err());
    }
}
