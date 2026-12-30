//! The checks on a plugin's item, the replace-by-key rule and the caps.

use super::*;
use serde_json::json;

fn git() -> PluginId {
    PluginId::parse("git").unwrap()
}

fn other() -> PluginId {
    PluginId::parse("other").unwrap()
}

fn input(key: &str) -> Value {
    json!({ "key": key, "kind": "pull-request", "label": "#1" })
}

fn item_of(plugin: &PluginId, key: &str) -> MetaItem {
    MetaInput::parse(&input(key))
        .unwrap()
        .into_item(plugin)
        .unwrap()
}

fn refused(value: Value) -> String {
    MetaInput::parse(&value)
        .and_then(|i| i.into_item(&git()))
        .expect_err("refused")
        .to_string()
}

#[test]
fn a_full_item_is_owned_by_the_plugin_that_asked() {
    let value = json!({
        "key": "pr:o/r#1", "kind": "pull-request", "label": "#1", "state": "open",
        "url": "https://github.com/o/r/pull/1", "title": "Fix it",
        "data": { "number": 1 },
        "actions": [{ "id": "show-changes", "label": "Show changes", "command": "show-pr" }],
    });
    let item = MetaInput::parse(&value).unwrap().into_item(&git()).unwrap();
    assert_eq!(item.plugin, git());
    let wire = serde_json::to_value(&item).unwrap();
    assert_eq!(wire["plugin"], "git");
    assert_eq!(wire["actions"][0]["command"], "show-pr");
    assert_eq!(serde_json::from_value::<MetaItem>(wire).unwrap(), item);
}

#[test]
fn the_owner_is_never_the_plugins_to_say() {
    let mut value = input("k");
    value["plugin"] = json!("other");
    let why = MetaInput::parse(&value).unwrap_err();
    assert!(why.is_invalid(), "{why}");
}

#[test]
fn a_bad_field_is_refused_with_its_name() {
    let mut cases = Vec::new();
    for (field, value) in [
        ("key", json!("")),
        ("key", json!("a\nb")),
        ("label", json!("x".repeat(LABEL_MAX + 1))),
        ("kind", json!("  ")),
        ("state", json!("Open")),
        ("state", json!("1open")),
        ("url", json!("javascript:alert(1)")),
        ("url", json!("ftp://example.com/x")),
        ("url", json!("https://user:pw@example.com/")),
        ("url", json!("https://exa mple.com/")),
        ("url", json!("not a url")),
        ("title", json!("t".repeat(TITLE_MAX + 1))),
        ("data", json!([1])),
        ("data", json!({ "big": "x".repeat(DATA_MAX) })),
    ] {
        let mut item = input("k");
        item[field] = value;
        cases.push((field, refused(item)));
    }
    for (field, why) in cases {
        assert!(
            why.contains(field) || why.contains("address"),
            "{field}: {why}"
        );
    }
}

#[test]
fn lengths_count_utf16_units_as_the_shell_does() {
    // One emoji is two UTF-16 units: 21 of them are 42 > LABEL_MAX, though only 21 characters.
    let label = "😀".repeat(21);
    assert_eq!(label.chars().count(), 21);
    assert_eq!(units(&label), 42);
    let mut item = input("k");
    item["label"] = json!(label);
    assert!(refused(item).contains("label"));
    let mut ok = input("k");
    ok["label"] = json!("😀".repeat(20));
    assert!(MetaInput::parse(&ok).unwrap().into_item(&git()).is_ok());
}

#[test]
fn actions_are_checked() {
    let action = |id: &str| json!({ "id": id, "label": "L", "command": "c" });
    let mut item = input("k");
    item["actions"] = json!([action("a"), action("a")]);
    assert!(refused(item).contains("two actions"));
    let mut item = input("k");
    item["actions"] = json!([action("A")]);
    assert!(refused(item).contains("action id"));
    let mut item = input("k");
    item["actions"] = json!(
        (0..=ACTIONS_MAX)
            .map(|i| action(&format!("a{i}")))
            .collect::<Vec<_>>()
    );
    assert!(refused(item).contains("at most"));
    let mut item = input("k");
    item["actions"] = json!([{ "id": "a", "label": "L", "command": "c", "extra": 1 }]);
    assert!(MetaInput::parse(&item).is_err());
}

#[test]
fn setting_a_key_again_replaces_the_item_in_place() {
    let first = item_of(&git(), "a");
    let second = item_of(&git(), "b");
    let items = changed_by(&[], &git(), &MetaChange::Set(first)).unwrap();
    let items = changed_by(&items, &git(), &MetaChange::Set(second)).unwrap();
    let mut newer = item_of(&git(), "a");
    newer.state = Some("merged".into());
    let items = changed_by(&items, &git(), &MetaChange::Set(newer)).unwrap();
    let keys: Vec<_> = items.iter().map(|i| i.key.as_str()).collect();
    assert_eq!(keys, ["a", "b"]);
    assert_eq!(items[0].state.as_deref(), Some("merged"));
}

#[test]
fn the_same_key_of_two_plugins_is_two_items() {
    let items = changed_by(&[], &git(), &MetaChange::Set(item_of(&git(), "k"))).unwrap();
    let items = changed_by(&items, &other(), &MetaChange::Set(item_of(&other(), "k"))).unwrap();
    assert_eq!(items.len(), 2);
    let items = changed_by(&items, &git(), &MetaChange::Remove("k".into())).unwrap();
    assert_eq!(items.len(), 1);
    assert_eq!(items[0].plugin, other(), "a plugin removes only its own");
    assert!(owns(&items, &other()) && !owns(&items, &git()));
}

#[test]
fn a_plugin_cannot_set_an_item_it_does_not_own() {
    let theirs = item_of(&other(), "k");
    let why = changed_by(&[], &git(), &MetaChange::Set(theirs)).unwrap_err();
    assert!(why.is_invalid());
}

#[test]
fn the_caps_refuse_a_new_item_but_not_a_replacement() {
    let mut items = Vec::new();
    for i in 0..ITEMS_PER_PLUGIN_MAX {
        items = changed_by(
            &items,
            &git(),
            &MetaChange::Set(item_of(&git(), &format!("k{i}"))),
        )
        .unwrap();
    }
    let over = changed_by(&items, &git(), &MetaChange::Set(item_of(&git(), "more")));
    assert!(
        matches!(
            over,
            Err(MetaRefusal::Full {
                max: ITEMS_PER_PLUGIN_MAX,
                ..
            })
        ),
        "{over:?}"
    );
    assert!(changed_by(&items, &git(), &MetaChange::Set(item_of(&git(), "k3"))).is_ok());
    // Another plugin fills the rest, up to the conversation's cap.
    for i in 0..(ITEMS_MAX - ITEMS_PER_PLUGIN_MAX) {
        items = changed_by(
            &items,
            &other(),
            &MetaChange::Set(item_of(&other(), &format!("o{i}"))),
        )
        .unwrap();
    }
    assert_eq!(items.len(), ITEMS_MAX);
    let full = changed_by(
        &items,
        &other(),
        &MetaChange::Set(item_of(&other(), "one-more")),
    );
    assert!(
        matches!(full, Err(MetaRefusal::Full { max: ITEMS_MAX, .. })),
        "{full:?}"
    );
}

#[test]
fn params_are_read_strictly() {
    let set = SetParams::parse(
        &json!({ "item": input("k"), "conversation": "c_01JD3X9A2K0000000000000000" }),
    );
    assert!(set.is_ok(), "{set:?}");
    assert!(SetParams::parse(&json!({})).is_err());
    assert!(SetParams::parse(&json!({ "item": input("k"), "plugin": "x" })).is_err());
    assert!(SetParams::parse(&json!({ "item": input("k"), "conversation": 3 })).is_err());
    assert_eq!(
        RemoveParams::parse(&json!({ "key": "k" }))
            .unwrap()
            .conversation,
        None
    );
    assert!(RemoveParams::parse(&json!({ "key": 1 })).is_err());
    assert_eq!(
        ListParams::parse(&Value::Null).unwrap(),
        ListParams::default()
    );
    assert!(ListParams::parse(&json!({ "nope": 1 })).is_err());
}
