//! The order of a plugin's settings: kept from `plugin.json`'s text to the settings page.

use super::{PluginSettings, SettingsPage};
use crate::plugin::manifest::parse;
use serde_json::json;

/// A manifest whose settings are not in the order of their keys, `host` written twice.
const MAIL: &str = r#"{
  "id": "mail", "name": "Mail", "version": "1.0.0", "api": 1,
  "settings": {
    "provider": { "type": "string", "default": "imap" },
    "host": { "type": "string" },
    "port": { "type": "integer", "default": 993 },
    "host": { "type": "string", "default": "localhost" },
    "name": { "type": "string" }
  }
}"#;

#[test]
fn the_manifest_keeps_the_order_its_text_writes() {
    let m = parse(MAIL).unwrap();
    assert_eq!(m.settings_order, ["provider", "host", "port", "name"]);
    // The repeated key keeps its last value, as a map reads it.
    assert_eq!(m.settings["host"].default, Some(json!("localhost")));
    let page = SettingsPage::new(
        m.id.as_str(),
        m.settings.clone(),
        &m.settings_order,
        PluginSettings::defaults("mail", &m.settings),
    );
    assert_eq!(page.order, ["provider", "host", "port", "name"]);
}

#[test]
fn the_order_holds_exactly_the_keys_of_the_schema() {
    let m = parse(MAIL).unwrap();
    let mut schema = m.settings.clone();
    schema.remove("port");
    let order = ["name", "gone", "host", "name"].map(String::from);
    let page = SettingsPage::new(
        "mail",
        schema,
        &order,
        PluginSettings::defaults("mail", &m.settings),
    );
    // Not in the schema: left out; repeated: once; missing from the order: after, by key.
    assert_eq!(page.order, ["name", "host", "provider"]);
    let keys: Vec<&String> = page.schema.keys().collect();
    let mut sorted: Vec<&String> = page.order.iter().collect();
    sorted.sort();
    assert_eq!(sorted, keys);
}

#[test]
fn the_page_carries_its_order_and_an_older_answer_reads_without_one() {
    let m = parse(MAIL).unwrap();
    let page = SettingsPage::new(
        "mail",
        m.settings.clone(),
        &m.settings_order,
        PluginSettings::defaults("mail", &m.settings),
    );
    let mut wire = serde_json::to_value(&page).unwrap();
    assert_eq!(wire["order"], json!(["provider", "host", "port", "name"]));
    wire.as_object_mut().unwrap().remove("order");
    let older: SettingsPage = serde_json::from_value(wire).unwrap();
    assert!(older.order.is_empty());
}
