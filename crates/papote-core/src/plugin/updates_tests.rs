use super::*;
use crate::plugin::install::{InstalledIndex, InstalledPlugin, InstalledVersion};
use crate::plugin::remote::RemoteCard;
use std::collections::{BTreeMap, BTreeSet};

const PAPOTE: &str = "0.5.0";

fn sid(id: &str) -> SourceId {
    SourceId::parse(id).unwrap()
}

fn version(v: &str, papote: Option<&str>, security: bool) -> ListingVersion {
    ListingVersion {
        version: v.to_owned(),
        papote: papote.map(str::to_owned),
        published: None,
        security,
        card: RemoteCard::default(),
        has_logo: false,
    }
}

fn source(id: &str, usable: bool, versions: Vec<ListingVersion>) -> ListingSource {
    ListingSource {
        id: sid(id),
        usable,
        root_fingerprint: "ab".into(),
        plugins: BTreeMap::from([("notes".to_owned(), versions)]),
        yanked: BTreeMap::new(),
    }
}

fn from_source(id: &str) -> InstallOrigin {
    InstallOrigin::Source {
        id: id.into(),
        key_fingerprint: "ab".into(),
    }
}

fn installed(active: &str, origin: InstallOrigin) -> InstalledIndex {
    let mut index = InstalledIndex::default();
    let record = InstalledVersion {
        origin,
        checksum: "00".into(),
        installed_at: Timestamp(1),
    };
    index.plugins.insert(
        PluginId::parse("notes").unwrap(),
        InstalledPlugin {
            active: active.to_owned(),
            previous: None,
            versions: BTreeMap::from([(active.to_owned(), record)]),
        },
    );
    index
}

fn offers(sources: &[ListingSource], installed: &InstalledIndex) -> Vec<UpdateOffer> {
    update_offers(&Listing {
        sources,
        installed,
        local: &BTreeSet::new(),
        papote_version: PAPOTE,
    })
}

#[test]
fn the_highest_fitting_version_of_its_own_source_is_offered() {
    let acme = source(
        "acme",
        true,
        vec![
            version("1.3.0", Some(">=0.9.0"), false),
            version("1.2.1", Some(">=0.5.0"), false),
            version("1.0.0", None, false),
        ],
    );
    let got = offers(&[acme], &installed("1.0.0", from_source("acme")));
    assert_eq!(
        got,
        vec![UpdateOffer {
            plugin: PluginId::parse("notes").unwrap(),
            installed: "1.0.0".into(),
            offered: "1.2.1".into(),
            source: sid("acme"),
            security: false,
            change: UpdateChange::Minor,
            active_yanked: false,
            automatic: false,
        }]
    );
}

#[test]
fn nothing_fits_or_nothing_newer_offers_nothing() {
    let too_new = source("acme", true, vec![version("2.0.0", Some(">=1.0.0"), false)]);
    assert!(offers(&[too_new], &installed("1.0.0", from_source("acme"))).is_empty());
    let older = source("acme", true, vec![version("0.9.0", None, false)]);
    assert!(offers(&[older], &installed("1.0.0", from_source("acme"))).is_empty());
}

#[test]
fn only_the_plugins_own_healthy_source_offers() {
    let other = source("other", true, vec![version("9.0.0", None, false)]);
    let own_sick = source("acme", false, vec![version("2.0.0", None, false)]);
    let sources = [other, own_sick];
    assert!(offers(&sources, &installed("1.0.0", from_source("acme"))).is_empty());
    let file = InstallOrigin::File { path: "x".into() };
    assert!(offers(&sources, &installed("1.0.0", file)).is_empty());
    assert!(offers(&sources, &installed("1.0.0", InstallOrigin::Recovered)).is_empty());
}

#[test]
fn a_security_fix_up_to_the_offered_version_flags_the_offer() {
    let acme = source(
        "acme",
        true,
        vec![
            version("1.0.2", None, false),
            version("1.0.1", None, true),
            version("1.0.0", None, true),
        ],
    );
    let got = offers(&[acme], &installed("1.0.0", from_source("acme")));
    assert_eq!(got[0].offered, "1.0.2");
    assert!(got[0].security);
    assert_eq!(got[0].change, UpdateChange::Patch);
    let beyond = source(
        "acme",
        true,
        vec![
            version("1.1.0", Some(">=9.0.0"), true),
            version("1.0.1", None, false),
        ],
    );
    let got = offers(&[beyond], &installed("1.0.0", from_source("acme")));
    assert!(!got[0].security, "a fix the offer does not reach");
}

fn withdrawn(sources: &[ListingSource], installed: &InstalledIndex) -> Vec<WithdrawnVersion> {
    withdrawn_versions(&Listing {
        sources,
        installed,
        local: &BTreeSet::new(),
        papote_version: PAPOTE,
    })
}

#[test]
fn a_withdrawn_active_version_with_nothing_newer_is_listed_not_offered() {
    let mut acme = source("acme", true, vec![version("1.0.0", None, false)]);
    acme.yanked.insert("notes".into(), vec!["1.0.0".into()]);
    let index = installed("1.0.0", from_source("acme"));
    assert!(offers(std::slice::from_ref(&acme), &index).is_empty());
    assert_eq!(
        withdrawn(std::slice::from_ref(&acme), &index),
        vec![WithdrawnVersion {
            plugin: PluginId::parse("notes").unwrap(),
            version: "1.0.0".into(),
            source: sid("acme"),
        }]
    );
    // A newer version that needs a later Papote is no offer either.
    acme.plugins.insert(
        "notes".into(),
        vec![version("2.0.0", Some(">=9.0.0"), false)],
    );
    assert_eq!(withdrawn(std::slice::from_ref(&acme), &index).len(), 1);
    // A source with a problem says nothing.
    acme.usable = false;
    assert!(withdrawn(&[acme], &index).is_empty());
}

#[test]
fn a_withdrawn_active_version_with_a_newer_one_is_only_an_offer() {
    let mut acme = source("acme", true, vec![version("1.1.0", None, false)]);
    acme.yanked.insert("notes".into(), vec!["1.0.0".into()]);
    let index = installed("1.0.0", from_source("acme"));
    assert!(offers(std::slice::from_ref(&acme), &index)[0].active_yanked);
    assert!(withdrawn(&[acme], &index).is_empty());
}

#[test]
fn a_withdrawn_file_install_or_other_version_is_not_listed() {
    let mut acme = source("acme", true, vec![version("1.0.0", None, false)]);
    acme.yanked.insert("notes".into(), vec!["1.0.0".into()]);
    let file = InstallOrigin::File { path: "x".into() };
    assert!(withdrawn(std::slice::from_ref(&acme), &installed("1.0.0", file)).is_empty());
    assert!(withdrawn(&[acme], &installed("1.1.0", from_source("acme"))).is_empty());
}

#[test]
fn a_withdrawn_active_version_is_flagged() {
    let mut acme = source("acme", true, vec![version("2.0.0", None, false)]);
    acme.yanked
        .insert("notes".into(), vec!["1.0.0".into(), "0.1.0".into()]);
    let got = offers(
        std::slice::from_ref(&acme),
        &installed("1.0.0", from_source("acme")),
    );
    assert!(got[0].active_yanked);
    assert_eq!(got[0].change, UpdateChange::Major);
    let got = offers(&[acme], &installed("1.5.0", from_source("acme")));
    assert!(!got[0].active_yanked);
}

#[test]
fn the_params_refuse_an_unknown_field_as_every_method_does() {
    let read = |v| serde_json::from_value::<PluginUpdatesParams>(v);
    assert_eq!(
        read(serde_json::json!({})).ok(),
        Some(PluginUpdatesParams {})
    );
    assert!(read(serde_json::json!({ "force": true })).is_err());
}
