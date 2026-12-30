//! Each grant records the copy of its plugin it was given to ([`PluginGrant::place`]): at add
//! the one the person was shown, at load (once) the one found for a grant an earlier Papote
//! saved. A grant whose copy is not the one found now is held back: listed and removable, but
//! given nothing more, until the person adds the plugin again.

use super::tests::{Setup, dev, setup_with};
use super::*;
use crate::fakes::block_on;
use crate::plugin::added::PluginRef;
use crate::plugin::grant_place::GrantPlace;
use crate::plugin::manifest::parse;
use crate::time::Timestamp;
use serde_json::json;

fn folder(path: &str) -> GrantPlace {
    GrantPlace::Folder { path: path.into() }
}

fn tool() -> serde_json::Value {
    json!({ "id": "tool", "name": "Tool", "version": "1.0.0", "api": 1,
        "permissions": { "network": ["https://a.example"] } })
}

fn stored(s: &Setup, plugin: &str) -> PluginGrant {
    let list = block_on(s.gateway.store.added_plugins(&dev())).unwrap();
    list.into_iter()
        .find(|g| g.plugin.as_str() == plugin)
        .unwrap()
}

/// `tool` added to `dev` while its copy found is the folder `path`.
fn added_from(path: &str) -> Setup {
    let s = setup_with(vec![tool()]);
    s.plugins.set_plugin_place("tool", Some(folder(path)));
    let plan = block_on(s.gateway.add_plan(&dev(), "tool")).unwrap();
    block_on(s.gateway.add(&dev(), "tool", &plan)).unwrap();
    s
}

#[test]
fn an_add_records_the_copy_shown_and_is_refused_when_another_took_the_id_meanwhile() {
    let s = setup_with(vec![tool()]);
    s.plugins
        .set_plugin_place("tool", Some(folder("C:/a/tool")));
    let plan = block_on(s.gateway.add_plan(&dev(), "tool")).unwrap();
    assert_eq!(plan.plugins[0].place, Some(folder("C:/a/tool")));
    s.plugins
        .set_plugin_place("tool", Some(folder("C:/b/tool")));
    let refused = PluginRef {
        id: "tool".into(),
        name: Some("Tool".into()),
    };
    assert_eq!(
        block_on(s.gateway.add(&dev(), "tool", &plan)),
        Err(GatewayError::Refused(ChangeRefusal::Changed(refused)))
    );
    assert!(
        block_on(s.gateway.store.added_plugins(&dev()))
            .unwrap()
            .is_empty()
    );
    let plan = block_on(s.gateway.add_plan(&dev(), "tool")).unwrap();
    block_on(s.gateway.add(&dev(), "tool", &plan)).unwrap();
    assert_eq!(stored(&s, "tool").place, Some(folder("C:/b/tool")));
}

#[test]
fn the_load_places_an_earlier_grant_once_with_the_copy_found_then_never_again() {
    let s = setup_with(vec![tool()]);
    let found = s.plugins.found();
    let mut old = PluginGrant::of(found.get("tool").unwrap(), Timestamp(1));
    old.place = None;
    let gone = json!({ "id": "gone", "name": "Gone", "version": "1.0.0", "api": 1 });
    let mut lost = PluginGrant::of(&parse(&gone.to_string()).unwrap(), Timestamp(1));
    lost.place = None;
    block_on(s.gateway.store.set_added_plugins(&dev(), vec![old, lost])).unwrap();
    s.plugins
        .set_plugin_place("tool", Some(folder("C:/a/tool")));
    block_on(s.gateway.load()).unwrap();
    assert_eq!(stored(&s, "tool").place, Some(folder("C:/a/tool")));
    // Not on this computer at the first start: no copy fits it from then on.
    assert_eq!(stored(&s, "gone").place, Some(GrantPlace::Unknown));
    let told = s.plugins.added(&dev());
    assert!(told.iter().all(|g| g.place.is_some()), "{told:?}");

    // Another copy takes the id before the next start: the place stays the first one's.
    s.plugins
        .set_plugin_place("tool", Some(folder("C:/b/tool")));
    block_on(s.gateway.load()).unwrap();
    let grant = stored(&s, "tool");
    assert_eq!(grant.place, Some(folder("C:/a/tool")));
    assert!(s.gateway.held_back(&grant).is_some());
}

#[test]
fn a_held_back_grant_is_given_nothing_more_but_is_listed_removed_and_added_again() {
    let s = added_from("C:/a/tool");
    assert_eq!(s.gateway.held_back(&stored(&s, "tool")), None);
    s.plugins
        .set_plugin_place("tool", Some(folder("C:/b/tool")));
    let why = s.gateway.held_back(&stored(&s, "tool")).unwrap();
    assert!(
        why.contains("C:/a/tool") && why.contains("C:/b/tool"),
        "{why}"
    );
    assert!(why.contains("add it again"), "{why}");

    let err = block_on(s.gateway.allow_tool(&dev(), "tool", "any")).unwrap_err();
    let GatewayError::Plugin(PluginError::Unavailable(said)) = &err else {
        panic!("{err:?}");
    };
    assert!(said.contains("held back"), "{said}");
    assert!(stored(&s, "tool").allowed_tools.is_empty());
    // Its page still shows what it was granted, and removing it works.
    let shown = block_on(s.gateway.grant_of(&dev(), "tool")).unwrap();
    assert_eq!(shown.place, Some(folder("C:/a/tool")));
    block_on(s.gateway.remove(&dev(), "tool")).unwrap();

    let plan = block_on(s.gateway.add_plan(&dev(), "tool")).unwrap();
    assert_eq!(plan.plugins[0].place, Some(folder("C:/b/tool")));
    block_on(s.gateway.add(&dev(), "tool", &plan)).unwrap();
    let grant = stored(&s, "tool");
    assert_eq!(grant.place, Some(folder("C:/b/tool")));
    assert_eq!(s.gateway.held_back(&grant), None);
    block_on(s.gateway.allow_tool(&dev(), "tool", "any")).unwrap();
}

#[test]
fn the_same_copy_read_again_keeps_its_grant_in_force() {
    // A dev reload of the same folder: the place found is the one recorded.
    let s = added_from("C:/a/tool");
    block_on(s.gateway.reload("tool")).unwrap();
    let grant = stored(&s, "tool");
    assert_eq!(grant.place, Some(folder("C:/a/tool")));
    assert_eq!(s.gateway.held_back(&grant), None);
    block_on(s.gateway.allow_tool(&dev(), "tool", "any")).unwrap();
}
