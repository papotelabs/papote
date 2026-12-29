use super::*;

#[test]
fn ids_and_folders_are_checked_part_by_part() {
    for good in ["a", "a/b", "auth/login/sign-in", "1/2/3/4/5/6/7/8"] {
        assert!(check_scenario_id(good).is_ok(), "{good}");
    }
    for bad in [
        "",
        "/",
        "/a",
        "a/",
        "a//b",
        "../a",
        "a/../b",
        "a/..",
        "./a",
        "a\\b",
        "C:/a",
        "A/b",
        "a b/c",
        "-a/b",
        "a/b-",
        "a/é",
        "1/2/3/4/5/6/7/8/9",
    ] {
        assert!(check_scenario_id(bad).is_err(), "{bad:?}");
    }
    for good in ["", "a", "a/b", "1/2/3/4/5/6/7"] {
        assert!(check_dir(good).is_ok(), "{good:?}");
    }
    for bad in [
        "/",
        "/a",
        "a/",
        "..",
        "a/..",
        "a\\b",
        "/etc",
        "1/2/3/4/5/6/7/8",
    ] {
        assert!(check_dir(bad).is_err(), "{bad:?}");
    }
    assert!(check_scenario_id(&format!("{}/x", "a".repeat(61))).is_err());
}

#[test]
fn an_id_splits_and_joins() {
    assert_eq!((dir_of("a/b/c"), name_of("a/b/c")), ("a/b", "c"));
    assert_eq!((dir_of("c"), name_of("c")), ("", "c"));
    assert_eq!(join_id("", "c").unwrap(), "c");
    assert_eq!(join_id("a/b", "c").unwrap(), "a/b/c");
    assert!(join_id("1/2/3/4/5/6/7", "c").is_ok());
    assert!(join_id("1/2/3/4/5/6/7/8", "c").is_err());
    assert!(join_id("../x", "c").is_err());
    assert!(is_within("a/b", "a") && is_within("a", "a") && !is_within("ab", "a"));
}

fn store() -> (tempfile::TempDir, Store) {
    let dir = tempfile::tempdir().unwrap();
    let store = Store::new(dir.path().join("qa"));
    (dir, store)
}

#[test]
fn a_folder_is_created_renamed_and_deleted_when_empty() {
    let (_keep, s) = store();
    s.create_scenario_dir("auth/login").unwrap();
    assert!(s.scenario_dir_exists("auth").unwrap());
    assert!(
        s.create_scenario_dir("auth/login")
            .unwrap_err()
            .contains("exists")
    );
    assert!(s.create_scenario_dir("../x").is_err());
    assert!(s.create_scenario_dir("").is_err());
    s.rename_scenario_dir("auth/login", "auth/sign").unwrap();
    assert!(s.scenario_dir_exists("auth/sign").unwrap());
    assert!(!s.scenario_dir_exists("auth/login").unwrap());
    assert!(
        s.rename_scenario_dir("auth/sign", "auth/sign/in")
            .unwrap_err()
            .contains("itself")
    );
    assert!(
        s.rename_scenario_dir("nope", "x")
            .unwrap_err()
            .contains("does not exist")
    );
    s.create_scenario_dir("other").unwrap();
    assert!(
        s.rename_scenario_dir("other", "auth/sign")
            .unwrap_err()
            .contains("exists")
    );
    let why = s.delete_scenario_dir("auth").unwrap_err();
    assert!(why.contains("not empty") && why.contains("1 item"), "{why}");
    s.delete_scenario_dir("auth/sign").unwrap();
    s.delete_scenario_dir("auth").unwrap();
    assert!(!s.scenario_dir_exists("auth").unwrap());
    assert!(
        s.delete_scenario_dir("auth")
            .unwrap_err()
            .contains("does not exist")
    );
}

#[test]
fn a_rename_that_goes_too_deep_is_refused() {
    let (_keep, s) = store();
    s.create_scenario_dir("a/b/c/d").unwrap();
    s.create_scenario_dir("x/y/z").unwrap();
    let why = s.rename_scenario_dir("a", "x/y/z/w/a").unwrap_err();
    assert!(why.contains("deep"), "{why}");
    assert!(s.scenario_dir_exists("a/b/c/d").unwrap());
    s.rename_scenario_dir("a", "x/a").unwrap();
    assert!(s.scenario_dir_exists("x/a/b/c/d").unwrap());
}
