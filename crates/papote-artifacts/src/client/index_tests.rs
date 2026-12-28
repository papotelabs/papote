use super::*;
use crate::repo::target_from_bytes;

fn put(targets: &mut BTreeMap<String, Target>, name: &str, record: &Record) {
    targets.insert(name.into(), target_from_bytes(name.as_bytes(), record));
}

fn on(channel: Channel) -> Record {
    let mut r = Record::new(channel);
    r.papote = Some(">=0.1".into());
    r.published = Some("2026-11-25T09:00:00Z".into());
    r
}

fn versions(plugins: &BTreeMap<String, IndexedPlugin>, id: &str) -> Vec<String> {
    plugins[id]
        .versions
        .iter()
        .map(|v| v.version.clone())
        .collect()
}

#[test]
fn stable_sees_stable_beta_sees_both_and_yanked_is_hidden() {
    let mut t = BTreeMap::new();
    put(&mut t, "plugins/wiki/1.0.0/wiki.zip", &on(Channel::Stable));
    put(
        &mut t,
        "plugins/wiki/1.1.0-beta.1/wiki.zip",
        &on(Channel::Beta),
    );
    let mut yanked = on(Channel::Stable);
    yanked.yanked = true;
    put(&mut t, "plugins/wiki/0.9.0/wiki.zip", &yanked);
    put(&mut t, "plugins/beta-only/0.1.0/b.zip", &on(Channel::Beta));

    let stable = plugins_of(&t, Channel::Stable);
    assert_eq!(versions(&stable, "wiki"), ["1.0.0"]);
    assert_eq!(stable["wiki"].yanked, ["0.9.0"]);
    assert!(
        !stable.contains_key("beta-only"),
        "nothing offered: not listed"
    );

    let beta = plugins_of(&t, Channel::Beta);
    assert_eq!(versions(&beta, "wiki"), ["1.1.0-beta.1", "1.0.0"]);
    assert_eq!(versions(&beta, "beta-only"), ["0.1.0"]);
}

#[test]
fn a_plugin_with_every_version_yanked_is_kept_with_its_yanked_list() {
    let mut t = BTreeMap::new();
    let mut yanked = on(Channel::Stable);
    yanked.yanked = true;
    put(&mut t, "plugins/legacy/1.0.0/legacy.zip", &yanked);
    put(&mut t, "plugins/wiki/1.0.0/wiki.zip", &on(Channel::Stable));

    let plugins = plugins_of(&t, Channel::Stable);
    assert!(plugins["legacy"].versions.is_empty());
    assert_eq!(plugins["legacy"].yanked, ["1.0.0"]);
    assert_eq!(offered_count(&plugins), 1, "only wiki is offered");
}

#[test]
fn other_layouts_and_unreadable_records_are_left_out() {
    let mut t = BTreeMap::new();
    put(&mut t, "plugins/wiki/1.0.0/logo.svg", &on(Channel::Stable));
    put(
        &mut t,
        "plugins/wiki/not-a-version/wiki.zip",
        &on(Channel::Stable),
    );
    put(&mut t, "plugins/Bad_Id/1.0.0/x.zip", &on(Channel::Stable));
    put(&mut t, "papote/1.0.0/papote.zip", &on(Channel::Stable));
    put(&mut t, "plugins/two/1.0.0/a.zip", &on(Channel::Stable));
    put(&mut t, "plugins/two/1.0.0/b.zip", &on(Channel::Stable));
    let mut bad = target_from_bytes(b"x", &on(Channel::Stable));
    bad.custom
        .insert("yanked".into(), serde_json::json!("false"));
    t.insert("plugins/bad/1.0.0/bad.zip".into(), bad);
    let mut foreign = target_from_bytes(b"x", &on(Channel::Stable));
    foreign.custom.clear();
    t.insert("plugins/foreign/1.0.0/f.zip".into(), foreign);

    assert!(plugins_of(&t, Channel::Beta).is_empty());
}

#[test]
fn a_bad_icon_is_dropped_and_an_index_without_one_still_parses() {
    let mut t = BTreeMap::new();
    let mut r = on(Channel::Stable);
    r.card.icon = Some("Not An Icon!".into());
    put(&mut t, "plugins/wiki/1.0.0/wiki.zip", &r);
    let plugins = plugins_of(&t, Channel::Stable);
    assert_eq!(plugins["wiki"].versions[0].card.icon, None);

    let old: IndexedCard = serde_json::from_str(r#"{"name":"Wiki","keywords":[]}"#).unwrap();
    assert_eq!(old.icon, None);
    let json = serde_json::to_string(&old).unwrap();
    assert!(!json.contains("icon"), "{json}");
}

fn good_mark() -> serde_json::Value {
    serde_json::json!({
        "colouring": "fig",
        "pieces": [{ "tone": "accent", "points": [[0.0, 0.0], [16.0, 0.0], [8.0, 12.5]] }]
    })
}

#[test]
fn a_mark_goes_from_the_record_to_the_index_and_back_through_json() {
    let mut t = BTreeMap::new();
    let mut r = on(Channel::Stable);
    r.card.mark = Some(good_mark().to_string());
    // Through the target's `custom`, as the signed metadata carries it: text, no floats.
    let target = target_from_bytes(b"x", &r);
    assert!(target.custom["mark"].is_string());
    let read = Record::read(&target.custom).unwrap().unwrap();
    assert_eq!(read, r);
    t.insert("plugins/wiki/1.0.0/wiki.zip".into(), target);

    let plugins = plugins_of(&t, Channel::Stable);
    let json = serde_json::to_string(&plugins).unwrap();
    let back: BTreeMap<String, IndexedPlugin> = serde_json::from_str(&json).unwrap();
    assert_eq!(back, plugins);
    assert_eq!(back["wiki"].versions[0].card.mark, Some(good_mark()));
}

#[test]
fn a_bad_mark_is_dropped_and_an_index_without_one_still_parses() {
    let bad = [
        serde_json::json!({ "colouring": "fig", "pieces": [] }),
        serde_json::json!({ "colouring": "nope", "pieces": [] }),
        serde_json::json!({ "colouring": "fig", "extra": 1, "pieces": [] }),
        serde_json::json!({ "colouring": "fig", "pieces": [
            { "tone": "ink", "points": [[0.0, 0.0], [17.0, 0.0], [8.0, 8.0]] }] }),
        serde_json::json!({ "colouring": "fig", "pieces": [
            { "tone": "ink", "points": [[0.0, 0.0], [1.0, 1.0]] }] }),
        serde_json::json!("fig"),
    ];
    let bad = bad
        .into_iter()
        .map(|m| m.to_string())
        .chain(["not json".to_string(), String::new()]);
    for mark in bad {
        let mut t = BTreeMap::new();
        let mut r = on(Channel::Stable);
        r.card.name = Some("Wiki".into());
        r.card.mark = Some(mark.clone());
        put(&mut t, "plugins/wiki/1.0.0/wiki.zip", &r);
        let plugins = plugins_of(&t, Channel::Stable);
        let card = &plugins["wiki"].versions[0].card;
        assert_eq!(card.mark, None, "{mark}");
        assert_eq!(card.name.as_deref(), Some("Wiki"), "the card stays: {mark}");
    }

    let old: IndexedCard = serde_json::from_str(r#"{"name":"Wiki","keywords":[]}"#).unwrap();
    assert_eq!(old.mark, None);
    let json = serde_json::to_string(&old).unwrap();
    assert!(!json.contains("mark"), "{json}");
}

#[test]
fn the_card_is_checked_field_by_field_and_the_logo_must_be_beside_it() {
    let mut t = BTreeMap::new();
    let mut r = on(Channel::Stable);
    r.card = Card {
        name: Some("Wiki".into()),
        description: Some("x".repeat(MAX_DESCRIPTION + 1)),
        category: Some("Docs\nand more".into()),
        publisher: Some("Acme".into()),
        keywords: vec!["docs".into(), "x".repeat(MAX_KEYWORD + 1), "notes".into()],
        logo: Some("plugins/wiki/1.0.0/logo.svg".into()),
        icon: Some("book-open".into()),
        mark: Some(good_mark().to_string()),
        experimental: true,
        reviewed: true,
    };
    r.security = true;
    r.published = Some("last tuesday".into());
    put(&mut t, "plugins/wiki/1.0.0/wiki.zip", &r);
    put(&mut t, "plugins/wiki/1.0.0/logo.svg", &on(Channel::Stable));
    let mut elsewhere = on(Channel::Stable);
    elsewhere.card.logo = Some("plugins/wiki/1.0.0/logo.svg".into());
    put(&mut t, "plugins/other/1.0.0/o.zip", &elsewhere);

    let plugins = plugins_of(&t, Channel::Stable);
    let v = &plugins["wiki"].versions[0];
    assert_eq!(v.card.name.as_deref(), Some("Wiki"));
    assert_eq!(v.card.description, None, "over-long");
    assert_eq!(v.card.category, None, "not one line");
    assert_eq!(v.card.publisher.as_deref(), Some("Acme"));
    assert_eq!(v.card.keywords, ["docs", "notes"]);
    assert_eq!(v.card.icon.as_deref(), Some("book-open"));
    assert_eq!(v.card.mark, Some(good_mark()));
    assert!(v.card.reviewed);
    assert!(v.security);
    assert_eq!(v.published, None, "not a time");
    assert_eq!(v.papote.as_deref(), Some(">=0.1"));
    let logo = v.logo.as_ref().unwrap();
    assert_eq!(logo.target, "plugins/wiki/1.0.0/logo.svg");
    assert_eq!(logo.sha256.len(), 64);
    assert_eq!(v.package.target, "plugins/wiki/1.0.0/wiki.zip");
    assert_eq!(v.package.length, "plugins/wiki/1.0.0/wiki.zip".len() as u64);
    assert_eq!(
        plugins["other"].versions[0].logo, None,
        "a logo of another plugin's folder"
    );
}

#[test]
fn an_index_or_record_without_reviewed_reads_not_reviewed() {
    let mut t = BTreeMap::new();
    put(&mut t, "plugins/wiki/1.0.0/wiki.zip", &on(Channel::Stable));
    assert!(
        !plugins_of(&t, Channel::Stable)["wiki"].versions[0]
            .card
            .reviewed
    );

    let old: IndexedCard = serde_json::from_str(r#"{"name":"Wiki","keywords":[]}"#).unwrap();
    assert!(!old.reviewed);
    assert!(!serde_json::to_string(&old).unwrap().contains("reviewed"));
    let on: IndexedCard = serde_json::from_str(r#"{"keywords":[],"reviewed":true}"#).unwrap();
    assert!(on.reviewed);
}

#[test]
fn a_papote_range_that_does_not_read_leaves_the_version_out_rather_than_fit_all() {
    let mut t = BTreeMap::new();
    put(&mut t, "plugins/wiki/1.0.0/wiki.zip", &on(Channel::Stable));
    let ranges = [
        serde_json::json!(5),
        serde_json::json!([">=0.1"]),
        serde_json::json!("x".repeat(201)),
    ];
    for (i, range) in ranges.into_iter().enumerate() {
        let mut broken = target_from_bytes(b"x", &on(Channel::Stable));
        broken.custom.insert("papote".into(), range);
        t.insert(format!("plugins/wiki/1.1.{i}/wiki.zip"), broken);
    }
    let mut open = target_from_bytes(b"x", &on(Channel::Stable));
    open.custom.remove("papote");
    t.insert("plugins/wiki/0.9.0/wiki.zip".into(), open);

    let plugins = plugins_of(&t, Channel::Stable);
    assert_eq!(versions(&plugins, "wiki"), ["1.0.0", "0.9.0"]);
    assert_eq!(plugins["wiki"].versions[1].papote, None);
}
