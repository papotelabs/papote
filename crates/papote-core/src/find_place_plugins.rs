//! The places of one plugin added to a workspace, for `papote.find_place` (wiki: Show links,
//! Plugin tabs): the `places` its `shell.tab` entries declare, and one place per setting of its
//! manifest, which the settings page already marks `setting-<key>` with no declaration. Pure: the
//! engine says which tabs show now (their `when`, as far as the core can judge it).

use crate::find_place::Place;
use crate::ids::WorkspaceSlug;
use crate::plugin::contribute::TabEntry;
use crate::plugin::manifest::Manifest;
use crate::plugin::slot_route::{HandlerRoute, address};
use crate::plugin::tab_places::shell_anchor;
use crate::show_link::{SHOW_PREFIX, parse_show};

/// `manifest`'s places in `workspace`: each place of every tab `tab_shows` keeps, in manifest
/// order, then each setting, by key. A place whose link would not be a valid `show:` link is
/// left out (the manifest reader refuses what it can see; this is the last guard).
pub fn plugin_places(
    manifest: &Manifest,
    workspace: &WorkspaceSlug,
    tab_shows: &dyn Fn(&TabEntry) -> bool,
) -> Vec<Place> {
    let plugin = manifest.id.as_str();
    let tab_places = manifest
        .contribute
        .tabs
        .iter()
        .filter(|tab| tab_shows(tab))
        .flat_map(|tab| tab.places.iter().map(move |place| (tab, place)))
        .map(|(tab, place)| {
            let route = address(
                &HandlerRoute {
                    tab: tab.id.clone(),
                    path: place.path.clone(),
                    query: place.query.clone(),
                    pane: None,
                },
                workspace,
                &manifest.id,
            );
            let mut where_ = format!("{} tab", tab.title.trim());
            for segment in &place.path {
                where_.push_str(" › ");
                where_.push_str(segment);
            }
            Place {
                id: shell_anchor(plugin, &place.anchor),
                title: place.title.clone(),
                description: place.description.clone().unwrap_or_default(),
                where_,
                link: format!(
                    "{SHOW_PREFIX}{route}#{}",
                    shell_anchor(plugin, &place.anchor)
                ),
                plugin: Some(plugin.to_owned()),
            }
        });
    let settings = manifest.settings.iter().map(|(key, schema)| {
        let mut where_ = format!("Settings › {}", manifest.name.trim());
        if schema.advanced {
            where_.push_str(" › Advanced");
        }
        Place {
            id: format!("{plugin}.setting.{key}"),
            title: schema.title.clone().unwrap_or_else(|| key.clone()),
            description: schema.description.clone().unwrap_or_default(),
            where_,
            link: format!(
                "{SHOW_PREFIX}/settings/plugins/plugin/{plugin}?ws={workspace}#setting-{key}"
            ),
            plugin: Some(plugin.to_owned()),
        }
    });
    tab_places
        .chain(settings)
        .filter(|p| parse_show(&p.link).is_ok())
        .collect()
}
