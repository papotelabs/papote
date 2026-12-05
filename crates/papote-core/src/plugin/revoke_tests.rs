//! Taking entries out of a grant: only what is there, all or nothing, matched as written.

// A broken test setup panics: that is a failing test.
#![allow(clippy::unwrap_used)]

use super::*;
use crate::plugin::host::HostCapability;
use crate::plugin::permissions::{FilePermissions, ProgramPermissions, SecretDecl};

fn secret(id: &str) -> SecretDecl {
    SecretDecl {
        id: id.into(),
        label: id.into(),
        description: "why".into(),
    }
}

fn strings(list: &[&str]) -> Vec<String> {
    list.iter().map(|s| (*s).to_owned()).collect()
}

fn granted() -> Permissions {
    Permissions {
        files: FilePermissions {
            read: strings(&["${workspace}"]),
            write: strings(&["${workspace}/out"]),
            cache: Vec::new(),
        },
        programs: ProgramPermissions {
            always: strings(&["git>=2.40", "node"]),
            detect: strings(&["cargo"]),
            homes: None,
        },
        network: strings(&["https://a.example", "https://b.example"]),
        embed: Vec::new(),
        secrets: vec![secret("token"), secret("key")],
        host: vec![HostCapability::ClipboardWrite, HostCapability::GlobalKey],
    }
}

#[test]
fn revoking_takes_only_the_named_entries() {
    let entries = Permissions {
        network: strings(&["https://b.example"]),
        programs: ProgramPermissions {
            always: strings(&["git>=2.40"]),
            detect: Vec::new(),
            homes: None,
        },
        // Matched by id: the label and description shown need not be sent back exactly.
        secrets: vec![SecretDecl {
            description: String::new(),
            ..secret("token")
        }],
        host: vec![HostCapability::GlobalKey],
        ..Permissions::default()
    };
    let (next, revoked) = revoke(&granted(), &entries).unwrap();
    assert_eq!(next.network, ["https://a.example"]);
    assert_eq!(next.programs.always, ["node"]);
    assert_eq!(next.programs.detect, ["cargo"]);
    assert_eq!(next.secrets, [secret("key")]);
    assert_eq!(next.host, [HostCapability::ClipboardWrite]);
    assert_eq!(next.files, granted().files);
    assert!(!revoked.files, "no file root was taken");
}

#[test]
fn a_file_root_is_revoked_and_said_to_need_a_restart() {
    let entries = Permissions {
        files: FilePermissions {
            write: strings(&["${workspace}/out"]),
            ..FilePermissions::default()
        },
        ..Permissions::default()
    };
    let (next, revoked) = revoke(&granted(), &entries).unwrap();
    assert!(next.files.write.is_empty());
    assert_eq!(next.files.read, ["${workspace}"]);
    assert!(revoked.files);
}

#[test]
fn an_entry_not_in_the_grant_takes_nothing() {
    let entries = Permissions {
        network: strings(&["https://a.example", "https://gone.example"]),
        ..Permissions::default()
    };
    assert_eq!(
        revoke(&granted(), &entries),
        Err(RevokeFault::NotGranted(
            "network: \"https://gone.example\"".into()
        ))
    );
    // Written otherwise, or under the other list, is not the entry granted.
    for entries in [
        Permissions {
            programs: ProgramPermissions {
                always: strings(&["git"]),
                detect: Vec::new(),
                homes: None,
            },
            ..Permissions::default()
        },
        Permissions {
            programs: ProgramPermissions {
                always: strings(&["cargo"]),
                detect: Vec::new(),
                homes: None,
            },
            ..Permissions::default()
        },
        Permissions {
            secrets: vec![secret("other")],
            ..Permissions::default()
        },
        Permissions {
            host: vec![HostCapability::CaptureScreen],
            ..Permissions::default()
        },
    ] {
        assert!(
            matches!(
                revoke(&granted(), &entries),
                Err(RevokeFault::NotGranted(_))
            ),
            "{entries:?}"
        );
    }
}

#[test]
fn naming_nothing_is_refused_and_a_repeat_is_taken_once() {
    assert_eq!(
        revoke(&granted(), &Permissions::default()),
        Err(RevokeFault::Empty)
    );
    let twice = Permissions {
        network: strings(&["https://a.example", "https://a.example"]),
        ..Permissions::default()
    };
    let (next, _) = revoke(&granted(), &twice).unwrap();
    assert_eq!(next.network, ["https://b.example"]);
}

#[test]
fn the_program_names_still_granted_are_both_lists_by_name() {
    assert_eq!(granted_program_names(&granted()), ["git", "node", "cargo"]);
}

#[test]
fn a_revoked_program_takes_its_tool_homes_with_it() {
    let mut with_homes = granted();
    with_homes.programs.homes = serde_json::from_value(serde_json::json!({
        "cargo": ["CARGO_HOME"], "node": ["RUSTUP_HOME"],
    }))
    .unwrap();
    let cargo = Permissions {
        programs: ProgramPermissions {
            detect: strings(&["cargo"]),
            ..ProgramPermissions::default()
        },
        ..Permissions::default()
    };
    let (next, _) = revoke(&with_homes, &cargo).unwrap();
    assert!(next.programs.homes_of("cargo").is_empty());
    assert_eq!(next.programs.homes_of("node").len(), 1);
    next.validate().unwrap();
    let node = Permissions {
        programs: ProgramPermissions {
            always: strings(&["node"]),
            ..ProgramPermissions::default()
        },
        ..Permissions::default()
    };
    let (last, _) = revoke(&next, &node).unwrap();
    assert_eq!(last.programs.homes, None);
}
