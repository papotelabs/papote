//! The tool folders of a plugin's programs (`permissions.programs.homes`): the person's own,
//! given to their program only, never reaching Papote's folders, each variable once.

use crate::plugin::permissions::Permissions;
use crate::plugin::sandbox::*;
use crate::plugin::sandbox_tests::{abs, grant, inputs};
use std::path::PathBuf;

/// Permissions read as a manifest writes them.
fn permissions(value: serde_json::Value) -> Permissions {
    serde_json::from_value(value).unwrap()
}

#[test]
fn tool_homes_are_the_persons_folders_given_to_their_program_only() {
    let p = permissions(serde_json::json!({ "programs": {
        "always": ["git", "cargo"],
        "homes": { "cargo": ["RUSTUP_HOME", "CARGO_HOME"] },
    } }));
    assert_eq!(p.validate(), Ok(()));
    let c = start_config(&grant(p.clone()), &inputs()).unwrap();
    let home = |variable: &str, folder: PathBuf| ProgramHome {
        program: "cargo".into(),
        variable: variable.into(),
        folder,
    };
    assert_eq!(
        c.homes,
        [
            home("RUSTUP_HOME", abs("home/benard/.rustup")),
            home("CARGO_HOME", abs("home/benard/.cargo")),
        ]
    );
    let back: StartConfig = serde_json::from_str(&serde_json::to_string(&c).unwrap()).unwrap();
    assert_eq!(back.homes, c.homes);

    // The person's own setting wins, when absolute.
    let set = |v: &str| (v == "CARGO_HOME").then(|| abs("tools/cargo"));
    let homes = program_homes(&grant(p.clone()), &inputs(), &set).unwrap();
    assert_eq!(homes[0].folder, abs("home/benard/.rustup"));
    assert_eq!(homes[1].folder, abs("tools/cargo"));
    let relative = |_: &str| Some(PathBuf::from("relative"));
    let homes = program_homes(&grant(p.clone()), &inputs(), &relative).unwrap();
    assert_eq!(homes[1].folder, abs("home/benard/.cargo"));

    // Never Papote's own folders, whoever set them.
    let inside = |_: &str| Some(abs("app/store"));
    assert!(matches!(
        program_homes(&grant(p.clone()), &inputs(), &inside),
        Err(GrantError::AppDataReachable(_))
    ));
    let compiled = |_: &str| Some(abs("compiled/demo"));
    assert!(matches!(
        program_homes(&grant(p.clone()), &inputs(), &compiled),
        Err(GrantError::CacheReachable(_))
    ));

    // No home folder on this machine: said as the machine's, as for a ${home} root.
    let mut no_home = inputs();
    no_home.paths.home = None;
    assert_eq!(
        program_homes(&grant(p), &no_home, &|_: &str| None),
        Err(GrantError::Unresolved("${home}"))
    );
}

#[test]
fn a_program_not_granted_gets_no_tool_home() {
    // A detected program with no recorded path is not granted, so neither is its folder.
    let p = permissions(serde_json::json!({ "programs": {
        "detect": ["cargo"],
        "homes": { "cargo": ["CARGO_HOME"] },
    } }));
    assert!(start_config(&grant(p), &inputs()).unwrap().homes.is_empty());
}

#[test]
fn a_grant_without_homes_reads_and_writes_as_before() {
    let p = permissions(serde_json::json!({ "programs": { "always": ["git"] } }));
    assert_eq!(p.programs.homes, None);
    let c = start_config(&grant(p.clone()), &inputs()).unwrap();
    assert!(c.homes.is_empty());
    assert!(!serde_json::to_string(&c).unwrap().contains("homes"));
    assert_eq!(
        serde_json::to_value(&p.programs).unwrap(),
        serde_json::json!({ "always": ["git"], "detect": [] })
    );
}

#[test]
fn a_home_named_twice_is_given_once_and_checked_each_time() {
    let p = permissions(serde_json::json!({ "programs": {
        "always": ["cargo"],
        "homes": { "cargo": ["CARGO_HOME", "CARGO_HOME"] },
    } }));
    let homes = program_homes(&grant(p), &inputs(), &|_: &str| None).unwrap();
    assert_eq!(homes.len(), 1);
    assert_eq!(homes[0].folder, abs("home/benard/.cargo"));
}

#[test]
fn a_hostile_setting_cannot_hand_over_papotes_folders() {
    let p = permissions(serde_json::json!({ "programs": {
        "always": ["cargo"],
        "homes": { "cargo": ["CARGO_HOME"] },
    } }));
    // The app data folder itself, a folder holding it, and the compiled root itself.
    for (folder, app_data) in [
        (abs("app"), true),
        (abs(""), true),
        (abs("compiled"), false),
    ] {
        let set = move |_: &str| Some(folder.clone());
        let result = program_homes(&grant(p.clone()), &inputs(), &set);
        match app_data {
            true => assert!(
                matches!(result, Err(GrantError::AppDataReachable(_))),
                "{result:?}"
            ),
            false => assert!(
                matches!(result, Err(GrantError::CacheReachable(_))),
                "{result:?}"
            ),
        }
    }
    // A home folder that is not absolute is no home.
    let mut relative = inputs();
    relative.paths.home = Some(PathBuf::from("home"));
    assert_eq!(
        program_homes(&grant(p), &relative, &|_: &str| None),
        Err(GrantError::Unresolved("${home}"))
    );
}
