//! Adding a source (`SourcesFile::add`) and the local folder's badge rule: a local folder
//! never carries a badge, whether it is added, edited or written by hand.

use super::*;
use crate::plugin::sources::{CATALOGUE_BADGE, SourceKind};
use serde_json::json;

fn globex() -> NewSource {
    NewSource {
        kind: SourceKind::CompanyCopy,
        name: "Globex plugins".into(),
        address: "https://plugins.globex.example/papote".into(),
        root_fingerprint: Some("9d42 e1b7".into()),
        channel: SourceChannel::Stable,
        badge: None,
        confirm_badge: false,
        root_badge: None,
    }
}

fn mine() -> NewSource {
    NewSource {
        kind: SourceKind::LocalFolder,
        name: "My plugins".into(),
        address: absolute("code/papote-plugins"),
        root_fingerprint: None,
        ..globex()
    }
}

/// An absolute folder on the machine running the tests.
fn absolute(rest: &str) -> String {
    let root = if cfg!(windows) { "D:\\" } else { "/" };
    format!("{root}{rest}")
}

#[test]
fn a_source_is_added_last_with_an_id_from_its_name_and_never_checked() {
    let mut file = SourcesFile::default();
    let id = file.add(globex()).unwrap();
    assert_eq!(id.as_str(), "globex-plugins");
    let added = file.get("globex-plugins").unwrap();
    assert_eq!(file.order().last(), Some(&id));
    assert_eq!(added.root_fingerprint.as_deref(), Some("9d42 e1b7"));
    assert!(added.enabled);
    assert_eq!(added.last_checked, None);
    assert_eq!(file.check(), Ok(()));

    let again = NewSource {
        address: "https://other.globex.example".into(),
        ..globex()
    };
    assert_eq!(file.add(again).unwrap().as_str(), "globex-plugins-2");
}

#[test]
fn a_new_source_never_takes_the_id_an_installed_plugin_names_as_its_origin() {
    // `globex-plugins` was removed, but a plugin installed from it still names it: a grant
    // given to that copy would fit a copy installed from a new source of the same id.
    let mut file = SourcesFile::default();
    let named = SourceId::parse("globex-plugins").unwrap();
    let id = file.add_avoiding(globex(), &[named]).unwrap();
    assert_eq!(id.as_str(), "globex-plugins-2");
    // Nothing installed names it: the source gets its own name's id.
    let mut file = SourcesFile::default();
    assert_eq!(
        file.add_avoiding(globex(), &[]).unwrap().as_str(),
        "globex-plugins"
    );
}
#[test]
fn a_reserved_name_takes_no_reserved_id_and_reserved_labels_are_refused() {
    let mut file = SourcesFile::default();
    let named = |name: &str| NewSource {
        name: name.into(),
        ..globex()
    };
    for name in [
        "Papote",
        "papote catalogue",
        "Local",
        "From a file",
        "Built-in",
    ] {
        assert_eq!(
            file.add(named(name)),
            Err(SourceRefusal::NameReserved { name: name.into() })
        );
    }
    let badged = NewSource {
        badge: Some("PAPOTE".into()),
        confirm_badge: true,
        ..globex()
    };
    assert!(matches!(
        file.add(badged),
        Err(SourceRefusal::NameReserved { .. })
    ));
    assert!(matches!(
        file.add(named(" padded")),
        Err(SourceRefusal::BadName { .. })
    ));
    assert_eq!(file, SourcesFile::default(), "nothing was added");
}

#[test]
fn a_badge_needs_confirmation_whether_given_or_granted_by_the_root() {
    let mut file = SourcesFile::default();
    let badged = NewSource {
        badge: Some("Globex".into()),
        ..globex()
    };
    assert_eq!(
        file.add(badged.clone()),
        Err(SourceRefusal::BadgeNeedsConfirmation {
            badge: "Globex".into()
        })
    );
    let papote_root = NewSource {
        root_badge: Some(CATALOGUE_BADGE.into()),
        address: "https://mirror.example".into(),
        ..globex()
    };
    assert_eq!(
        file.add(papote_root.clone()),
        Err(SourceRefusal::BadgeNeedsConfirmation {
            badge: CATALOGUE_BADGE.into()
        })
    );
    file.add(NewSource {
        confirm_badge: true,
        ..badged
    })
    .unwrap();
    file.add(NewSource {
        confirm_badge: true,
        ..papote_root
    })
    .unwrap();
    assert_eq!(
        file.get("globex-plugins").unwrap().badge.as_deref(),
        Some("Globex")
    );
}

#[test]
fn an_address_unfit_or_already_read_is_refused() {
    let mut file = SourcesFile::default();
    file.add(globex()).unwrap();
    let at = |kind: SourceKind, address: &str| NewSource {
        kind,
        address: address.into(),
        ..globex()
    };
    for (kind, address) in [
        (SourceKind::CompanyCopy, "http://plugins.globex.example"),
        (SourceKind::CommunityRegistry, "plugins.globex.example"),
        (SourceKind::OfflineExport, "relative/folder"),
    ] {
        assert!(
            matches!(
                file.add(at(kind, address)),
                Err(SourceRefusal::BadAddress { .. })
            ),
            "{address}"
        );
    }
    assert_eq!(
        file.add(at(
            SourceKind::CompanyCopy,
            "https://Plugins.Globex.example/papote/"
        )),
        Err(SourceRefusal::Duplicate {
            id: "globex-plugins".into()
        })
    );
    assert!(matches!(
        file.add(at(SourceKind::PapoteCatalogue, "https://x.example")),
        Err(SourceRefusal::BuiltIn { .. })
    ));
    let no_root = NewSource {
        root_fingerprint: None,
        address: "https://new.example".into(),
        ..globex()
    };
    assert!(matches!(
        file.add(no_root),
        Err(SourceRefusal::NotARepository { .. })
    ));
}

#[test]
fn a_local_folder_is_added_first_with_no_root_and_never_a_badge() {
    let mut file = SourcesFile::default();
    let badged = NewSource {
        badge: Some("Mine".into()),
        confirm_badge: true,
        ..mine()
    };
    assert_eq!(
        file.add(badged),
        Err(SourceRefusal::BadgeNotAllowed {
            badge: "Mine".into()
        })
    );
    let with_root = NewSource {
        root_fingerprint: Some("aaaa".into()),
        ..mine()
    };
    let id = file.add(with_root).unwrap();
    assert_eq!(file.order().first(), Some(&id), "a local folder goes first");
    let added = file.get(id.as_str()).unwrap();
    assert_eq!(added.root_fingerprint, None, "a folder has no root");
    assert_eq!(added.badge, None);
    assert_eq!(file.check(), Ok(()));
}

#[test]
fn a_local_folder_is_refused_a_badge_when_edited_even_confirmed() {
    let mut file = SourcesFile::default();
    let id = file.add(mine()).unwrap();
    let before = file.clone();
    let change = SourceChange {
        badge: Some(Some("Mine".into())),
        confirm_badge: true,
        ..SourceChange::default()
    };
    assert_eq!(
        file.update(id.as_str(), change),
        Err(SourceRefusal::BadgeNotAllowed {
            badge: "Mine".into()
        })
    );
    assert_eq!(file, before, "refused whole");
    // No badge stays no badge, and the rest of the edit is free.
    let rename = SourceChange {
        name: Some("Plugins I write".into()),
        badge: Some(None),
        ..SourceChange::default()
    };
    file.update(id.as_str(), rename).unwrap();
    assert_eq!(file.get(id.as_str()).unwrap().name, "Plugins I write");
}

#[test]
fn a_local_folders_badge_written_by_hand_is_dropped_not_a_fault() {
    let text = json!({ "version": 1, "sources": [
        { "id": "mine", "kind": "local-folder", "name": "Mine",
          "address": absolute("code"), "badge": "Mine" },
    ]});
    let read: SourcesFile = serde_json::from_value(text).unwrap();
    let mut unnormalized = read.clone();
    unnormalized.sources.push(SavedSource::catalogue());
    assert!(unnormalized.check().is_err(), "the invariant holds");
    let file = read.normalized();
    assert_eq!(file.check(), Ok(()));
    assert_eq!(file.get("mine").unwrap().badge, None);
}

#[test]
fn the_new_refusals_are_tagged_by_reason() {
    let refusal = SourceRefusal::BadgeNotAllowed {
        badge: "Mine".into(),
    };
    assert_eq!(
        serde_json::to_value(&refusal).unwrap(),
        json!({ "reason": "badge-not-allowed", "badge": "Mine" })
    );
    let changed = SourceRefusal::RootChanged {
        fingerprint: "9d42".into(),
    };
    assert_eq!(
        serde_json::to_value(&changed).unwrap(),
        json!({ "reason": "root-changed", "fingerprint": "9d42" })
    );
    for (refusal, reason) in [
        (
            SourceRefusal::BadAddress {
                message: "x".into(),
            },
            "bad-address",
        ),
        (
            SourceRefusal::SourceUnreachable {
                message: "x".into(),
            },
            "source-unreachable",
        ),
        (
            SourceRefusal::NotARepository {
                message: "x".into(),
            },
            "not-a-repository",
        ),
        (SourceRefusal::Duplicate { id: "x".into() }, "duplicate"),
    ] {
        assert_eq!(serde_json::to_value(&refusal).unwrap()["reason"], reason);
    }
}

#[test]
fn an_edit_is_refused_whole_and_the_catalogue_keeps_its_name_and_badge() {
    let mut file = SourcesFile::default();
    let catalogue = SourceId::catalogue();
    let current = file.get(catalogue.as_str()).unwrap().clone();
    for change in [
        SourceChange {
            name: Some("Mine now".into()),
            ..SourceChange::default()
        },
        SourceChange {
            badge: Some(None),
            ..SourceChange::default()
        },
    ] {
        let before = file.clone();
        assert_eq!(
            file.update(catalogue.as_str(), change),
            Err(SourceRefusal::BuiltIn {
                id: catalogue.to_string()
            })
        );
        assert_eq!(file, before);
    }
    // Its own name and badge again are no change; turning it off is the person's.
    let same = SourceChange {
        name: Some(current.name.clone()),
        badge: Some(current.badge.clone()),
        enabled: Some(false),
        ..SourceChange::default()
    };
    file.update(catalogue.as_str(), same).unwrap();
    assert!(!file.get(catalogue.as_str()).unwrap().enabled);

    // A good name with an unconfirmed badge: nothing of it is made.
    let id = file.add(globex()).unwrap();
    let before = file.clone();
    let half = SourceChange {
        name: Some("Renamed".into()),
        badge: Some(Some("Globex".into())),
        ..SourceChange::default()
    };
    assert_eq!(
        file.update(id.as_str(), half),
        Err(SourceRefusal::BadgeNeedsConfirmation {
            badge: "Globex".into()
        })
    );
    assert_eq!(file, before);
    let unknown = file.update("nope", SourceChange::default());
    assert_eq!(
        unknown,
        Err(SourceRefusal::UnknownSource { id: "nope".into() })
    );
}
