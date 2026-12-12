//! The saved sources: ids, the file's invariants and defaults, the changes and their
//! refusals, and the rows the shell reads.

use super::*;
use crate::plugin::sources_edit::{PluginUpdateSettingsChange, SourceChange, SourceRefusal};
use crate::plugin::sources_view::{CatalogueConfig, NO_CATALOGUE_ADDRESS, SourceState};
use serde_json::json;

fn acme() -> SavedSource {
    SavedSource {
        id: SourceId::parse("acme").unwrap(),
        kind: SourceKind::CompanyCopy,
        name: "Acme internal".into(),
        address: Some("https://plugins.acme.example/papote".into()),
        root_fingerprint: Some("4f9a 33c1".into()),
        channel: SourceChannel::Stable,
        enabled: true,
        badge: Some("Acme".into()),
        last_checked: None,
        unreachable_since: None,
        problem: None,
    }
}

fn with(id: &str) -> SavedSource {
    SavedSource {
        id: SourceId::parse(id).unwrap(),
        name: id.to_uppercase(),
        badge: None,
        ..acme()
    }
}

/// A file of `sources`, the catalogue added last as a read file gets it.
fn file(sources: Vec<SavedSource>) -> SourcesFile {
    SourcesFile {
        sources,
        ..SourcesFile::default()
    }
    .normalized()
}

fn configured() -> CatalogueConfig {
    CatalogueConfig {
        addresses: vec!["https://releases.papote.example".into()],
        root: Some(b"{}".to_vec()),
    }
}

#[test]
fn ids_are_slugs_and_new_ones_skip_the_taken_and_the_reserved() {
    assert!(SourceId::parse("acme-2").is_ok());
    for bad in ["", "Acme", "-acme", "acme-", "a b", "é"] {
        assert!(SourceId::parse(bad).is_err(), "{bad}");
    }
    let taken = [SourceId::parse("acme").unwrap()];
    assert_eq!(
        SourceId::for_name("Acme", &taken).unwrap().as_str(),
        "acme-2"
    );
    assert_eq!(
        SourceId::for_name("Café plugins", &[]).unwrap().as_str(),
        "cafe-plugins"
    );
    assert_eq!(
        SourceId::for_name("Local", &[]).unwrap().as_str(),
        "local-2"
    );
    assert_eq!(
        SourceId::for_name("Papote", &[]).unwrap().as_str(),
        "papote-2"
    );
    assert_eq!(SourceId::for_name("***", &[]).unwrap().as_str(), "source");
}

#[test]
fn the_default_is_the_catalogue_alone_on_with_the_default_update_settings() {
    let d = SourcesFile::default();
    assert_eq!(d.check(), Ok(()));
    assert_eq!(d.order(), [SourceId::catalogue()]);
    assert!(d.sources[0].enabled && d.sources[0].is_catalogue());
    assert_eq!(
        d.updates,
        PluginUpdateSettings {
            policy: PluginUpdatePolicy::Ask,
            check_at_start: true,
            check_daily: true
        }
    );
}

#[test]
fn the_spec_example_reads_and_missing_fields_take_their_defaults() {
    let text = json!({
        "version": 1,
        "updates": { "policy": "patch-security" },
        "sources": [
            { "id": "acme", "kind": "company-copy", "name": "Acme internal",
              "address": "https://plugins.acme.example/papote", "rootFingerprint": "4f9a 33c1",
              "channel": "beta", "enabled": true, "badge": "Acme",
              "lastChecked": 1764062000000_i64, "unreachableSince": null, "problem": null },
            { "id": "papote", "kind": "papote-catalogue", "name": "Something else",
              "badge": "Other", "address": "https://elsewhere.example" }
        ]
    });
    let read: SourcesFile = serde_json::from_value(text).unwrap();
    let read = read.normalized();
    assert_eq!(read.check(), Ok(()));
    assert_eq!(read.updates.policy, PluginUpdatePolicy::PatchSecurity);
    assert!(read.updates.check_at_start && read.updates.check_daily);
    assert_eq!(read.sources[0].channel, SourceChannel::Beta);
    let catalogue = &read.sources[1];
    assert!(catalogue.enabled, "enabled by default");
    assert_eq!(catalogue.name, CATALOGUE_NAME);
    assert_eq!(catalogue.badge.as_deref(), Some(CATALOGUE_BADGE));
    assert_eq!(catalogue.address, None, "the build gives it");
}

#[test]
fn a_file_without_the_catalogue_gets_it_last() {
    let read = file(vec![acme()]);
    let read = SourcesFile {
        sources: read
            .sources
            .into_iter()
            .filter(|s| !s.is_catalogue())
            .collect(),
        ..read
    };
    assert!(read.check().is_err());
    let read = read.normalized();
    assert_eq!(read.check(), Ok(()));
    assert_eq!(read.order().last(), Some(&SourceId::catalogue()));
}

#[test]
fn a_file_breaking_the_rules_is_refused() {
    let mut twice = SourcesFile::default();
    twice.sources.push(acme());
    twice.sources.push(acme());
    assert!(twice.check().unwrap_err().contains("twice"));

    let mut cases: Vec<(SavedSource, &str)> = vec![
        (
            SavedSource {
                id: SourceId::parse("papote").unwrap(),
                ..acme()
            },
            "only the Papote",
        ),
        (
            SavedSource {
                id: SourceId::parse("local").unwrap(),
                ..acme()
            },
            "reserved",
        ),
        (
            SavedSource {
                name: String::new(),
                ..acme()
            },
            "empty",
        ),
        (
            SavedSource {
                name: "Built-in".into(),
                ..acme()
            },
            "reserved to Papote",
        ),
        (
            SavedSource {
                badge: Some("papote".into()),
                ..acme()
            },
            "reserved to Papote",
        ),
        (
            SavedSource {
                address: Some("http://x.example".into()),
                ..acme()
            },
            "https",
        ),
        (
            SavedSource {
                address: None,
                ..acme()
            },
            "https",
        ),
        (
            SavedSource {
                root_fingerprint: None,
                ..acme()
            },
            "fingerprint",
        ),
        (
            SavedSource {
                kind: SourceKind::OfflineExport,
                address: Some("rel/dir".into()),
                ..acme()
            },
            "absolute",
        ),
    ];
    for unc in [r"\\server\share\export", "//server/share/export"] {
        let mut source = acme();
        (source.kind, source.address) = (SourceKind::OfflineExport, Some(unc.into()));
        cases.push((source, "network"));
    }
    cases.push((
        SavedSource {
            kind: SourceKind::LocalFolder,
            address: Some(std::env::temp_dir().display().to_string()),
            ..acme()
        },
        "no root",
    ));
    for (source, fault) in cases {
        let f = SourcesFile::default();
        let f = SourcesFile {
            sources: [vec![source.clone()], f.sources].concat(),
            ..f
        };
        let got = f.check();
        assert!(
            got.as_ref().is_err_and(|e| e.contains(fault)),
            "{source:?}: {got:?}, wanted {fault:?}"
        );
    }
    let future = SourcesFile {
        version: 2,
        ..SourcesFile::default()
    };
    assert!(future.check().is_err());
}

#[test]
fn reserved_labels_are_compared_folded() {
    for label in [
        "Papote",
        "PAPOTE catalogue",
        "built in",
        "From-a-File",
        "local",
    ] {
        assert!(is_reserved_label(label), "{label}");
    }
    for label in ["Papote fans", "Acme", "Localhost"] {
        assert!(!is_reserved_label(label), "{label}");
    }
}

#[test]
fn an_update_changes_what_it_names_and_keeps_the_rest() {
    let mut f = file(vec![acme()]);
    f.update(
        "acme",
        SourceChange {
            name: Some("Acme plugins".into()),
            enabled: Some(false),
            channel: Some(SourceChannel::Beta),
            ..SourceChange::default()
        },
    )
    .unwrap();
    let s = f.get("acme").unwrap();
    assert_eq!(
        (s.name.as_str(), s.enabled, s.channel),
        ("Acme plugins", false, SourceChannel::Beta)
    );
    assert_eq!(s.badge.as_deref(), Some("Acme"));
    assert_eq!(f.check(), Ok(()));
}

#[test]
fn a_new_badge_needs_confirmation_and_removing_one_does_not() {
    let mut f = file(vec![acme()]);
    let rebadge = |confirm| SourceChange {
        badge: Some(Some("Acme Corp".into())),
        confirm_badge: confirm,
        ..SourceChange::default()
    };
    assert_eq!(
        f.update("acme", rebadge(false)),
        Err(SourceRefusal::BadgeNeedsConfirmation {
            badge: "Acme Corp".into()
        })
    );
    assert_eq!(f.get("acme").unwrap().badge.as_deref(), Some("Acme"));
    f.update("acme", rebadge(true)).unwrap();
    assert_eq!(f.get("acme").unwrap().badge.as_deref(), Some("Acme Corp"));
    // The same badge again is no change.
    f.update("acme", rebadge(false)).unwrap();
    let clear = SourceChange {
        badge: Some(None),
        ..SourceChange::default()
    };
    f.update("acme", clear).unwrap();
    assert_eq!(f.get("acme").unwrap().badge, None);
}

#[test]
fn reserved_or_bad_names_and_badges_are_refused_whole() {
    let mut f = file(vec![acme()]);
    let before = f.clone();
    let named = |name: &str| SourceChange {
        name: Some(name.into()),
        enabled: Some(false),
        ..SourceChange::default()
    };
    assert_eq!(
        f.update("acme", named("From a file")),
        Err(SourceRefusal::NameReserved {
            name: "From a file".into()
        })
    );
    assert!(matches!(
        f.update("acme", named(" ")),
        Err(SourceRefusal::BadName { .. })
    ));
    assert!(matches!(
        f.update("acme", named(&"x".repeat(MAX_NAME_CHARS + 1))),
        Err(SourceRefusal::BadName { .. })
    ));
    let badge = SourceChange {
        badge: Some(Some("Papote".into())),
        confirm_badge: true,
        ..SourceChange::default()
    };
    assert_eq!(
        f.update("acme", badge),
        Err(SourceRefusal::NameReserved {
            name: "Papote".into()
        })
    );
    assert_eq!(f, before, "nothing changed");
    assert_eq!(
        f.update("nope", named("X")),
        Err(SourceRefusal::UnknownSource { id: "nope".into() })
    );
}

#[test]
fn the_catalogue_turns_off_and_changes_channel_but_keeps_its_name_badge_and_place() {
    let mut f = file(vec![acme()]);
    let off = SourceChange {
        enabled: Some(false),
        channel: Some(SourceChannel::Beta),
        name: Some(CATALOGUE_NAME.into()),
        badge: Some(Some(CATALOGUE_BADGE.into())),
        ..SourceChange::default()
    };
    f.update(CATALOGUE_ID, off).unwrap();
    assert!(!f.get(CATALOGUE_ID).unwrap().enabled);
    let built_in = Err(SourceRefusal::BuiltIn {
        id: CATALOGUE_ID.into(),
    });
    let rename = SourceChange {
        name: Some("Mine".into()),
        ..SourceChange::default()
    };
    assert_eq!(f.update(CATALOGUE_ID, rename), built_in);
    let unbadge = SourceChange {
        badge: Some(None),
        ..SourceChange::default()
    };
    assert_eq!(f.update(CATALOGUE_ID, unbadge), built_in);
    assert_eq!(
        f.remove(CATALOGUE_ID).map(|s| s.id),
        built_in.map(|()| SourceId::catalogue())
    );
    assert_eq!(f.remove("acme").unwrap().id.as_str(), "acme");
    assert_eq!(f.order(), [SourceId::catalogue()]);
}

#[test]
fn moving_puts_a_source_before_another_or_last() {
    let mut f = file(vec![with("a"), with("b"), with("c")]);
    let ids = |f: &SourcesFile| f.order().iter().map(|i| i.to_string()).collect::<Vec<_>>();
    f.move_before("c", Some("a")).unwrap();
    assert_eq!(ids(&f), ["c", "a", "b", "papote"]);
    f.move_before("c", None).unwrap();
    assert_eq!(ids(&f), ["a", "b", "papote", "c"]);
    f.move_before("papote", Some("a")).unwrap();
    assert_eq!(ids(&f), ["papote", "a", "b", "c"]);
    f.move_before("b", Some("b")).unwrap();
    assert_eq!(ids(&f), ["papote", "a", "b", "c"]);
    assert_eq!(
        f.move_before("a", Some("zz")),
        Err(SourceRefusal::UnknownSource { id: "zz".into() })
    );
    assert_eq!(ids(&f), ["papote", "a", "b", "c"]);
}

#[test]
fn update_settings_change_only_what_is_given() {
    let s = PluginUpdateSettings::default().with(PluginUpdateSettingsChange {
        policy: Some(PluginUpdatePolicy::Never),
        check_daily: Some(false),
        ..PluginUpdateSettingsChange::default()
    });
    assert_eq!(
        (s.policy, s.check_at_start, s.check_daily),
        (PluginUpdatePolicy::Never, true, false)
    );
}

#[test]
fn a_refusal_is_tagged_by_reason() {
    let data = serde_json::to_value(SourceRefusal::BadgeNeedsConfirmation { badge: "A".into() });
    assert_eq!(
        data.unwrap(),
        json!({ "reason": "badge-needs-confirmation", "badge": "A" })
    );
}

#[test]
fn the_catalogue_of_a_build_without_address_or_root_is_not_configured() {
    let f = SourcesFile::default();
    let row = &f.views(&CatalogueConfig::default())[0];
    assert_eq!(row.state, SourceState::NotConfigured);
    assert_eq!(row.message.as_deref(), Some(NO_CATALOGUE_ADDRESS));
    assert!(row.built_in && !row.derived && row.address.is_none());
    let no_root = CatalogueConfig {
        root: None,
        ..configured()
    };
    let row = &f.views(&no_root)[0];
    assert_eq!(row.state, SourceState::NotConfigured);
    assert_eq!(
        row.address.as_deref(),
        Some("https://releases.papote.example")
    );
    let http = CatalogueConfig {
        addresses: vec!["http://releases.papote.example".into()],
        ..configured()
    };
    assert!(
        f.views(&http)[0]
            .message
            .as_ref()
            .unwrap()
            .contains("https")
    );
    assert_eq!(f.views(&configured())[0].state, SourceState::Checking);
}

#[test]
fn the_state_follows_on_off_then_the_last_check() {
    let at = crate::time::Timestamp(5);
    let state = |s: SavedSource| file(vec![s]).views(&configured())[0].clone();
    let ok = state(SavedSource {
        last_checked: Some(at),
        ..acme()
    });
    assert_eq!((ok.state, ok.last_checked), (SourceState::Ok, Some(at)));
    let down = state(SavedSource {
        problem: Some(SourceProblem::Unreachable),
        unreachable_since: Some(at),
        ..acme()
    });
    assert_eq!(
        (down.state, down.since),
        (SourceState::Unreachable, Some(at))
    );
    let expired = state(SavedSource {
        problem: Some(SourceProblem::Expired),
        ..acme()
    });
    assert_eq!(expired.state, SourceState::Expired);
    let refused = state(SavedSource {
        problem: Some(SourceProblem::Untrusted),
        ..acme()
    });
    assert_eq!(refused.state, SourceState::Untrusted);
    let off = state(SavedSource {
        enabled: false,
        problem: Some(SourceProblem::Expired),
        ..acme()
    });
    assert_eq!(off.state, SourceState::Off);
    assert_eq!(
        off.address.as_deref(),
        Some("https://plugins.acme.example/papote")
    );
    let mut catalogue_off = SourcesFile::default();
    catalogue_off.sources[0].enabled = false;
    assert_eq!(
        catalogue_off.views(&CatalogueConfig::default())[0].state,
        SourceState::Off
    );
}
