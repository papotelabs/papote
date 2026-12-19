use super::*;

fn store() -> (tempfile::TempDir, Store) {
    let dir = tempfile::tempdir().unwrap();
    let store = Store::new(dir.path().join(".papote").join("map"));
    (dir, store)
}

fn fields(name: &str, lat: f64, lon: f64) -> Fields {
    Fields {
        name: Some(name.into()),
        note: None,
        lat: Some(lat),
        lon: Some(lon),
    }
}

#[test]
fn no_file_is_no_place() {
    let (_dir, store) = store();
    assert_eq!(store.load().unwrap(), vec![]);
}

#[test]
fn adds_updates_and_removes_through_the_file() {
    let (dir, store) = store();
    let added = store
        .add("p_1".into(), fields("Office", 48.85, 2.35))
        .unwrap();
    assert_eq!(added.note, "");
    let text = std::fs::read_to_string(dir.path().join(".papote/map/places.json")).unwrap();
    assert!(text.contains("\"version\": 1"));
    assert!(text.ends_with('\n'));

    let patch = Fields {
        note: Some("Third floor".into()),
        ..Fields::default()
    };
    let changed = store.update("p_1", patch).unwrap();
    assert_eq!(
        (changed.name.as_str(), changed.note.as_str()),
        ("Office", "Third floor")
    );
    let moved = store
        .update(
            "p_1",
            Fields {
                lat: Some(1.0),
                lon: Some(2.0),
                name: Some("Home".into()),
                note: None,
            },
        )
        .unwrap();
    assert_eq!(
        (moved.lat, moved.lon, moved.name.as_str()),
        (1.0, 2.0, "Home")
    );
    assert_eq!(store.load().unwrap(), vec![moved.clone()]);

    assert_eq!(store.remove("p_1").unwrap(), moved);
    assert_eq!(store.load().unwrap(), vec![]);
    assert!(!dir.path().join(".papote/map/places.json.tmp").exists());
}

#[test]
fn an_unknown_id_is_refused() {
    let (_dir, store) = store();
    assert!(store.remove("p_9").unwrap_err().contains("p_9"));
    assert!(
        store
            .update("p_9", Fields::default())
            .unwrap_err()
            .contains("p_9")
    );
}

#[test]
fn a_new_place_needs_a_name_and_coordinates() {
    let (_dir, store) = store();
    let no_lat = Fields {
        lat: None,
        ..fields("A", 0.0, 0.0)
    };
    assert!(
        store
            .add("p".into(), no_lat)
            .unwrap_err()
            .contains("latitude")
    );
    let no_lon = Fields {
        lon: None,
        ..fields("A", 0.0, 0.0)
    };
    assert!(
        store
            .add("p".into(), no_lon)
            .unwrap_err()
            .contains("longitude")
    );
    let no_name = Fields {
        name: None,
        ..fields("A", 0.0, 0.0)
    };
    assert!(store.add("p".into(), no_name).unwrap_err().contains("name"));
    assert!(
        store
            .update(
                "x",
                Fields {
                    name: Some(String::new()),
                    ..Fields::default()
                }
            )
            .is_err()
    );
}

#[test]
fn reads_and_checks_fields() {
    let read =
        Fields::read(&json!({ "name": "  Café ", "note": null, "lat": 10, "lon": -20.5 })).unwrap();
    assert_eq!(
        read,
        Fields {
            name: Some("Café".into()),
            note: None,
            lat: Some(10.0),
            lon: Some(-20.5)
        }
    );
    assert_eq!(Fields::read(&json!({})).unwrap(), Fields::default());
    for bad in [
        json!({ "name": 3 }),
        json!({ "name": "" }),
        json!({ "name": "x".repeat(MAX_NAME + 1) }),
        json!({ "note": "x".repeat(MAX_NOTE + 1) }),
        json!({ "lat": "north" }),
        json!({ "lat": 91 }),
        json!({ "lon": -181 }),
    ] {
        assert!(Fields::read(&bad).is_err(), "{bad} should be refused");
    }
}

#[test]
fn keeps_keys_it_does_not_know() {
    let (dir, store) = store();
    let folder = dir.path().join(".papote/map");
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::write(
        folder.join(FILE_NAME),
        r#"{ "version": 1, "places": [ { "id": "a", "name": "A", "lat": 1, "lon": 2, "colour": "red" } ] }"#,
    )
    .unwrap();
    store
        .update(
            "a",
            Fields {
                note: Some("n".into()),
                ..Fields::default()
            },
        )
        .unwrap();
    let text = std::fs::read_to_string(folder.join(FILE_NAME)).unwrap();
    assert!(text.contains("\"colour\": \"red\""));
}

#[test]
fn never_writes_over_a_file_it_cannot_read() {
    let (dir, store) = store();
    let folder = dir.path().join(".papote/map");
    std::fs::create_dir_all(&folder).unwrap();
    let file = folder.join(FILE_NAME);
    for (text, why) in [
        ("{ nope", "not valid JSON"),
        (r#"{ "version": 2, "places": [] }"#, "newer Map plugin"),
        (r#"{ "places": [] }"#, "no \"version\""),
        (r#"{ "version": 1 }"#, "no \"places\""),
        (
            r#"{ "version": 1, "places": [3] }"#,
            "place 1: it is not an object",
        ),
        (
            r#"{ "version": 1, "places": [{ "name": "A", "lat": 0, "lon": 0 }] }"#,
            "no id",
        ),
        (
            r#"{ "version": 1, "places": [{ "id": "a", "lat": 0, "lon": 0 }] }"#,
            "no name",
        ),
        (
            r#"{ "version": 1, "places": [{ "id": "a", "name": "A", "lon": 0 }] }"#,
            "no lat",
        ),
        (
            r#"{ "version": 1, "places": [{ "id": "a", "name": "A", "lat": 0 }] }"#,
            "no lon",
        ),
        (
            r#"{ "version": 1, "places": [{ "id": "a", "name": "A", "lat": 99, "lon": 0 }] }"#,
            "latitude",
        ),
    ] {
        std::fs::write(&file, text).unwrap();
        let err = store.add("p".into(), fields("B", 0.0, 0.0)).unwrap_err();
        assert!(err.contains(why), "{text}: {err}");
        assert_eq!(std::fs::read_to_string(&file).unwrap(), text);
    }
}

#[test]
fn holds_at_most_max_places() {
    let (_dir, store) = store();
    let places: Vec<Place> = (0..MAX_PLACES)
        .map(|i| Place {
            id: format!("p{i}"),
            name: "A".into(),
            note: String::new(),
            lat: 0.0,
            lon: 0.0,
            extra: Map::new(),
        })
        .collect();
    store.save(&places).unwrap();
    assert!(
        store
            .add("x".into(), fields("B", 0.0, 0.0))
            .unwrap_err()
            .contains("1000")
    );
}

#[test]
fn a_folder_that_cannot_be_read_says_so() {
    let (dir, _) = store();
    // The file's path is a folder: reading it fails with something other than "not found".
    let folder = dir.path().join("odd");
    std::fs::create_dir_all(folder.join(FILE_NAME)).unwrap();
    let store = Store::new(&folder);
    assert!(store.load().unwrap_err().starts_with("Could not read"));
    let blocked = Store::new(folder.join(FILE_NAME).join("x").join(FILE_NAME));
    std::fs::write(folder.join(FILE_NAME).join("x"), "a file").unwrap();
    assert!(blocked.add("p".into(), fields("A", 0.0, 0.0)).is_err());
}
