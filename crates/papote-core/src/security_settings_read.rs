//! What `papote.get_security_settings` answers ([`crate::security_settings_tool`]): the
//! sections asked for, as the Settings pages show them. Papote's own permissions are not
//! repeated: `papote.list_permissions` reads them, and the section says so.

use crate::permission_items::{
    ALWAYS_LARGE_SETTINGS, Item, Kind, Preset, RiskSizes, Size, locked_rules,
};
use crate::security_settings::{NO_SECRET_STORE, SecurityNow};
use crate::security_settings_tool::Area;
use serde::Serialize;
use serde_json::{Map, Value, json};

/// What the `papotePermissions` section answers: where they are read.
pub const PERMISSIONS_NOTE: &str = "Read with papote__list_permissions, plugin \"papote\": its \
Granted programs and hosts, with their sizes, and its Blocked items.";

fn value(of: &impl Serialize) -> Value {
    serde_json::to_value(of).unwrap_or_default()
}

/// The result of `papote.get_security_settings`: the `sections` of `now`, for a conversation
/// on the level `conversation_level`.
pub fn listed(now: &SecurityNow, conversation_level: &str, sections: &[Area]) -> String {
    let mut out = Map::new();
    for section in sections {
        let answer = match section {
            Area::ApprovalLevels => levels(now, conversation_level),
            Area::RiskSizes => sizes(now),
            Area::PapotePermissions => PERMISSIONS_NOTE.into(),
            Area::Secrets => secrets(now),
        };
        out.insert(section.as_str().to_owned(), answer);
    }
    serde_json::to_string_pretty(&Value::Object(out)).unwrap_or_default()
}

/// The target's levels and Always deny list (the workspace's, or the template's).
fn levels(now: &SecurityNow, conversation_level: &str) -> Value {
    let levels: Vec<Value> = now
        .levels
        .iter()
        .map(|level| {
            let mut level_value = value(level);
            if let Some(map) = level_value.as_object_mut() {
                let built_in = Preset::from_id(&level.id).is_some();
                map.insert("builtIn".into(), built_in.into());
            }
            level_value
        })
        .collect();
    let denied: Vec<String> = now.always_deny.iter().map(Item::to_string).collect();
    json!({
        "target": now.target.as_str(),
        "conversationLevel": conversation_level,
        "lockedRulesFirst": value(&locked_rules()),
        "alwaysDeny": denied,
        "levels": levels,
    })
}

/// The Risk sizes table, each row with Papote's size where it differs.
fn sizes(now: &SecurityNow) -> Value {
    let shipped = RiskSizes::shipped();
    let papotes = |item: &Item| shipped.rows().iter().find(|r| r.item == *item);
    let rows: Vec<Value> = now
        .sizes
        .rows()
        .iter()
        .map(|row| {
            let mut row_value =
                json!({ "item": row.item.to_string(), "size": row.size.to_string() });
            let other = match papotes(&row.item) {
                Some(theirs) if theirs.size == row.size => None,
                Some(theirs) => Some(theirs.size.to_string()),
                None => Some("no row".to_owned()),
            };
            if let (Some(other), Some(map)) = (other, row_value.as_object_mut()) {
                map.insert("papotes".into(), other.into());
            }
            row_value
        })
        .collect();
    let kept = |item: &Item| now.sizes.rows().iter().any(|r| r.item == *item);
    let removed: Vec<Value> = shipped
        .rows()
        .iter()
        .filter(|r| !kept(&r.item))
        .map(|r| json!({ "item": r.item.to_string(), "papotes": r.size.to_string() }))
        .collect();
    let defaults: Map<String, Value> = Kind::ALL
        .iter()
        // A grant takes the size of what it wraps.
        .filter(|k| **k != Kind::PluginGrant)
        .map(|k| (k.as_str().to_owned(), Size::of_kind(*k).to_string().into()))
        .collect();
    let always: Vec<String> = ALWAYS_LARGE_SETTINGS
        .iter()
        .map(|setting| format!("settings.change:{setting}"))
        .collect();
    json!({
        "rows": rows,
        "removed": removed,
        "kindDefaults": defaults,
        "declaredByPlugins": value(&now.declared),
        "alwaysLarge": always,
    })
}

/// The store's state and the declared secrets: names, and whether each is set.
fn secrets(now: &SecurityNow) -> Value {
    let Some(secrets) = &now.secrets else {
        return NO_SECRET_STORE.into();
    };
    let plugins: Vec<Value> = secrets
        .plugins
        .iter()
        .map(|p| {
            let declared: Vec<Value> = p
                .secrets
                .iter()
                .map(|s| json!({ "id": s.id, "label": s.label, "set": s.set }))
                .collect();
            json!({ "plugin": p.plugin, "name": p.name, "secrets": declared })
        })
        .collect();
    let mut read = json!({
        "store": value(&secrets.status),
        "plugins": plugins,
        "undeclared": secrets.undeclared,
    });
    // Each `set` is null then: unknown, not unset.
    if let Some(why) = &secrets.unread {
        read["unread"] = json!(format!(
            "which secrets hold a value cannot be read now: {why}"
        ));
    }
    read
}
