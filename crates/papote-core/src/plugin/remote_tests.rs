use super::*;
use crate::plugin::install::{InstalledPlugin, InstalledVersion};
use crate::time::Timestamp;
use std::collections::BTreeMap;

const PAPOTE: &str = "0.5.0";

pub(super) fn sid(id: &str) -> SourceId {
    SourceId::parse(id).unwrap()
}

fn pid(id: &str) -> PluginId {
    PluginId::parse(id).unwrap()
}

pub(super) fn version(v: &str, papote: Option<&str>) -> ListingVersion {
    ListingVersion {
        version: v.to_owned(),
        papote: papote.map(str::to_owned),
        published: None,
        security: false,
        card: RemoteCard {
            name: Some(format!("Notes {v}")),
            ..RemoteCard::default()
        },
        has_logo: false,
    }
}

pub(super) fn source(
    id: &str,
    usable: bool,
    plugins: &[(&str, Vec<ListingVersion>)],
) -> ListingSource {
    ListingSource {
        id: sid(id),
        usable,
        // The key `from_source` installs with.
        root_fingerprint: "aaaa".into(),
        plugins: plugins
            .iter()
            .map(|(p, v)| ((*p).to_owned(), v.clone()))
            .collect(),
        yanked: BTreeMap::new(),
    }
}

pub(super) fn installed(entries: &[(&str, &str, InstallOrigin)]) -> InstalledIndex {
    let mut index = InstalledIndex::default();
    for (id, v, origin) in entries {
        let record = InstalledVersion {
            origin: origin.clone(),
            checksum: "00".into(),
            installed_at: Timestamp(1),
        };
        index.plugins.insert(
            pid(id),
            InstalledPlugin {
                active: (*v).to_owned(),
                previous: None,
                versions: BTreeMap::from([((*v).to_owned(), record)]),
            },
        );
    }
    index
}

pub(super) fn from_source(id: &str) -> InstallOrigin {
    InstallOrigin::Source {
        id: id.to_owned(),
        key_fingerprint: "aaaa".into(),
    }
}

pub(super) fn list(sources: &[ListingSource], index: &InstalledIndex) -> Vec<RemotePlugin> {
    remote_list(&Listing {
        sources,
        installed: index,
        local: &BTreeSet::new(),
        papote_version: PAPOTE,
    })
}

#[test]
fn the_offered_version_is_the_highest_that_fits_this_papote() {
    let a = source(
        "a",
        true,
        &[(
            "notes",
            vec![
                version("1.10.0", Some(">=0.9.0")),
                version("1.9.0", Some(">=0.5.0 <1.0.0")),
                version("1.2.0", None),
            ],
        )],
    );
    let out = list(&[a], &InstalledIndex::default());
    assert_eq!(out.len(), 1);
    let p = &out[0];
    assert_eq!(
        p.version, "1.9.0",
        "semver order, not text: 1.10 does not fit"
    );
    assert!(p.compatible);
    assert_eq!(
        p.card.name.as_deref(),
        Some("Notes 1.9.0"),
        "the card of that version"
    );
    assert_eq!(p.source, sid("a"));
    assert!(p.offers.is_empty());
    assert_eq!(p.installed, None);
    assert!(!p.stale);
}

#[test]
fn with_no_version_that_fits_the_newest_is_listed_incompatible() {
    let a = source(
        "a",
        true,
        &[(
            "notes",
            vec![
                version("2.0.0", Some(">=0.9.0")),
                version("1.0.0", Some("not a range")),
            ],
        )],
    );
    let p = &list(&[a], &InstalledIndex::default())[0];
    assert_eq!(p.version, "2.0.0");
    assert!(!p.compatible);
    assert_eq!(p.papote.as_deref(), Some(">=0.9.0"));
}

#[test]
fn the_higher_source_wins_and_the_others_are_offers() {
    let high = source("high", true, &[("notes", vec![version("1.0.0", None)])]);
    let low = source(
        "low",
        true,
        &[(
            "notes",
            vec![version("3.0.0", Some(">=9.0.0")), version("2.0.0", None)],
        )],
    );
    let p = &list(&[high, low], &InstalledIndex::default())[0];
    assert_eq!(p.source, sid("high"), "priority, not the higher version");
    assert_eq!(p.version, "1.0.0");
    assert_eq!(
        p.offers,
        vec![RemoteOffer {
            source: sid("low"),
            version: "2.0.0".into(),
            compatible: true,
            reviewed: false,
        }]
    );
}

#[test]
fn a_source_with_a_problem_lists_only_what_was_installed_from_it() {
    let sick = source(
        "sick",
        false,
        &[
            ("notes", vec![version("1.1.0", None)]),
            ("files", vec![version("1.0.0", None)]),
        ],
    );
    let ok = source("ok", true, &[("notes", vec![version("1.0.0", None)])]);
    let index = installed(&[("notes", "1.0.0", from_source("sick"))]);
    let out = list(&[sick, ok], &index);
    assert_eq!(out.len(), 1, "files is new from a sick source: not listed");
    let p = &out[0];
    assert_eq!(
        p.source,
        sid("sick"),
        "its own source, though it has a problem"
    );
    assert!(p.stale);
    let mine = p.installed.as_ref().unwrap();
    assert_eq!(mine.update, None, "nothing is offered from a sick source");
    assert_eq!(p.offers.len(), 1, "the healthy source is an offer");
    assert_eq!(p.offers[0].source, sid("ok"));
}

#[test]
fn an_installed_plugin_shows_its_own_source_and_updates_only_from_it() {
    let high = source("high", true, &[("notes", vec![version("9.0.0", None)])]);
    let own = source("own", true, &[("notes", vec![version("1.2.0", None)])]);
    let index = installed(&[("notes", "1.0.0", from_source("own"))]);
    let p = &list(&[high, own], &index)[0];
    assert_eq!(p.source, sid("own"));
    assert_eq!(p.version, "1.2.0");
    assert_eq!(p.offers[0].source, sid("high"));
    let mine = p.installed.as_ref().unwrap();
    assert_eq!(mine.version, "1.0.0");
    assert_eq!(mine.update.as_deref(), Some("1.2.0"));
}

#[test]
fn no_update_when_the_offer_is_not_newer_or_does_not_fit() {
    let own = source("own", true, &[("notes", vec![version("1.0.0", None)])]);
    let index = installed(&[("notes", "1.0.0", from_source("own"))]);
    let p = &list(std::slice::from_ref(&own), &index)[0];
    assert_eq!(p.installed.as_ref().unwrap().update, None);

    let newer = source(
        "own",
        true,
        &[("notes", vec![version("2.0.0", Some(">=9.0.0"))])],
    );
    let p = &list(&[newer], &index)[0];
    assert!(!p.compatible);
    assert_eq!(p.installed.as_ref().unwrap().update, None);
}

#[test]
fn a_file_install_is_never_updated_by_a_catalogue() {
    let a = source("a", true, &[("notes", vec![version("5.0.0", None)])]);
    let origin = InstallOrigin::File {
        path: "C:/notes.zip".into(),
    };
    let index = installed(&[("notes", "1.0.0", origin.clone())]);
    let p = &list(&[a], &index)[0];
    assert_eq!(p.source, sid("a"), "also available from a");
    assert_eq!(p.version, "5.0.0");
    let mine = p.installed.as_ref().unwrap();
    assert_eq!(mine.origin, origin);
    assert_eq!(mine.update, None);
}

#[test]
fn a_plugin_from_a_source_not_listed_falls_back_to_priority_with_no_update() {
    let a = source("a", true, &[("notes", vec![version("5.0.0", None)])]);
    let index = installed(&[("notes", "1.0.0", from_source("removed"))]);
    let p = &list(&[a], &index)[0];
    assert_eq!(p.source, sid("a"));
    assert_eq!(p.installed.as_ref().unwrap().update, None);
}

#[test]
fn a_local_copy_is_said() {
    let a = source("a", true, &[("notes", vec![version("1.0.0", None)])]);
    let local = BTreeSet::from(["notes".to_owned()]);
    let out = remote_list(&Listing {
        sources: &[a],
        installed: &InstalledIndex::default(),
        local: &local,
        papote_version: PAPOTE,
    });
    assert!(out[0].local_copy);
}

#[test]
fn a_plugin_with_every_version_yanked_is_not_offered() {
    let mut a = source("a", true, &[("legacy", Vec::new())]);
    a.yanked.insert("legacy".into(), vec!["1.0.0".into()]);
    assert!(list(&[a], &InstalledIndex::default()).is_empty());
}

#[test]
fn ids_and_versions_that_do_not_read_are_left_out() {
    let a = source(
        "a",
        true,
        &[
            ("Not An Id", vec![version("1.0.0", None)]),
            ("notes", vec![version("one", None), version("1.0.0", None)]),
            ("files", vec![version("x.y", None)]),
        ],
    );
    let out = list(&[a], &InstalledIndex::default());
    assert_eq!(out.len(), 1);
    assert_eq!(out[0].id, pid("notes"));
    assert_eq!(out[0].version, "1.0.0");
}
