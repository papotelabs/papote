//! The card fields of a record: written, read back, and read leniently.

use super::*;

#[test]
fn a_plugin_card_round_trips_and_is_read_leniently() {
    let mut custom = HashMap::new();
    let mut r = Record::new(Channel::Stable);
    r.card = Card {
        name: Some("Wiki".into()),
        description: Some("Pages".into()),
        category: None,
        publisher: Some("Papote".into()),
        keywords: vec!["docs".into(), "notes".into()],
        logo: Some("plugins/wiki/1.0.0/logo.svg".into()),
        icon: Some("book-open".into()),
        mark: Some(r#"{"colouring":"fig","pieces":[]}"#.into()),
        experimental: true,
        reviewed: true,
    };
    r.security = true;
    r.write(&mut custom);
    assert_eq!(custom["reviewed"], Value::Bool(true));
    assert_eq!(custom["icon"], "book-open");
    assert!(
        custom["mark"].is_string(),
        "text: signed JSON has no floats"
    );
    assert_eq!(custom["keywords"], serde_json::json!(["docs", "notes"]));
    assert_eq!(custom["security"], Value::Bool(true));
    assert_eq!(custom["experimental"], Value::Bool(true));
    assert!(!custom.contains_key("category"));
    assert_eq!(Record::read(&custom).unwrap(), Some(r.clone()));

    r.card = Card::default();
    r.security = false;
    r.write(&mut custom);
    for key in [
        "name",
        "description",
        "publisher",
        "keywords",
        "logo",
        "icon",
        "mark",
        "security",
        "experimental",
        "reviewed",
    ] {
        assert!(!custom.contains_key(key), "{key} stayed");
    }

    custom.insert("name".into(), Value::from(3));
    custom.insert("keywords".into(), serde_json::json!(["ok", 2, null]));
    custom.insert("security".into(), Value::from("true"));
    let read = Record::read(&custom).unwrap().unwrap();
    assert_eq!(read.card.name, None);
    assert_eq!(read.card.keywords, vec!["ok".to_string()]);
    assert!(!read.security, "a security flag that is not true is false");
    custom.insert("experimental".into(), Value::from("true"));
    assert!(!Record::read(&custom).unwrap().unwrap().card.experimental);
    custom.insert("reviewed".into(), Value::from("true"));
    assert!(!Record::read(&custom).unwrap().unwrap().card.reviewed);
}

#[test]
fn a_record_without_icon_or_reviewed_still_reads() {
    let mut custom = HashMap::new();
    custom.insert("channel".into(), Value::from("stable"));
    custom.insert("name".into(), Value::from("Wiki"));
    let read = Record::read(&custom).unwrap().unwrap();
    assert_eq!(read.card.icon, None);
    assert_eq!(read.card.mark, None);
    assert!(!read.card.reviewed, "an older record is not reviewed");
    assert_eq!(read.card.name.as_deref(), Some("Wiki"));
}
