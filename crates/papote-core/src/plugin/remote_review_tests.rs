//! The publisher and the "Reviewed by Papote" mark of an installed copy and of the other
//! sources' offers: bound to the source that signed them and to the exact version it signed
//! them for, never joined by plugin id alone.

use super::tests::{from_source, installed, list, sid, source, version};
use super::*;

/// The catalogue's id (`papote`): the reader sets `reviewed` only on its versions.
const CATALOGUE: &str = "papote";

/// `v`, as its source's signed record names its publisher and whether it was reviewed.
fn signed(v: &str, publisher: &str, reviewed: bool) -> ListingVersion {
    let mut out = version(v, None);
    out.card.publisher = Some(publisher.to_owned());
    out.card.reviewed = reviewed;
    out
}

/// The catalogue, listing `notes` at `versions`.
fn catalogue(versions: Vec<ListingVersion>) -> ListingSource {
    source(CATALOGUE, true, &[("notes", versions)])
}

fn mine(p: &RemotePlugin) -> &RemoteInstalled {
    p.installed.as_ref().expect("installed")
}

#[test]
fn installed_from_its_source_at_the_reviewed_version_keeps_the_mark() {
    let index = installed(&[("notes", "1.0.0", from_source(CATALOGUE))]);
    let p = &list(&[catalogue(vec![signed("1.0.0", "Acme", true)])], &index)[0];
    assert_eq!(mine(p).publisher.as_deref(), Some("Acme"));
    assert!(mine(p).reviewed);
}

#[test]
fn installed_at_a_listed_version_that_was_not_reviewed_has_no_mark() {
    let listed = vec![
        signed("1.1.0", "Acme", false),
        signed("1.0.0", "Acme Old", true),
    ];
    let index = installed(&[("notes", "1.1.0", from_source(CATALOGUE))]);
    let p = &list(&[catalogue(listed)], &index)[0];
    assert_eq!(mine(p).publisher.as_deref(), Some("Acme"));
    assert!(!mine(p).reviewed, "1.1.0 was not reviewed, 1.0.0 was");
}

#[test]
fn a_reviewed_older_version_keeps_its_mark_while_an_update_is_offered() {
    let listed = vec![
        signed("1.1.0", "Acme New", false),
        signed("1.0.0", "Acme", true),
    ];
    let index = installed(&[("notes", "1.0.0", from_source(CATALOGUE))]);
    let p = &list(&[catalogue(listed)], &index)[0];
    assert!(!p.card.reviewed, "the card is of 1.1.0, not reviewed");
    assert_eq!(mine(p).update.as_deref(), Some("1.1.0"));
    assert_eq!(mine(p).publisher.as_deref(), Some("Acme"), "1.0.0's record");
    assert!(mine(p).reviewed, "the version installed was reviewed");
}

#[test]
fn a_version_its_source_does_not_list_has_no_publisher_nor_mark() {
    let index = installed(&[("notes", "0.9.0", from_source(CATALOGUE))]);
    let p = &list(&[catalogue(vec![signed("1.0.0", "Acme", true)])], &index)[0];
    assert!(p.card.reviewed);
    assert_eq!(mine(p).publisher, None);
    assert!(!mine(p).reviewed);
}

#[test]
fn a_file_or_recovered_install_has_no_publisher_nor_mark() {
    let file = InstallOrigin::File {
        path: "C:/notes.zip".into(),
    };
    for origin in [file, InstallOrigin::Recovered] {
        let index = installed(&[("notes", "1.0.0", origin.clone())]);
        let p = &list(&[catalogue(vec![signed("1.0.0", "Acme", true)])], &index)[0];
        assert!(p.card.reviewed, "the catalogue's own card keeps its mark");
        assert_eq!(mine(p).publisher, None, "{origin:?}");
        assert!(!mine(p).reviewed, "{origin:?}");
    }
}

#[test]
fn installed_from_another_source_never_takes_the_catalogue_review() {
    let other = source(
        "acme",
        true,
        &[("notes", vec![signed("1.0.0", "Acme", false)])],
    );
    let index = installed(&[("notes", "1.0.0", from_source("acme"))]);
    let sources = [catalogue(vec![signed("1.0.0", "Papote", true)]), other];
    let p = &list(&sources, &index)[0];
    assert_eq!(p.source, sid("acme"), "its own source's card");
    assert_eq!(mine(p).publisher.as_deref(), Some("Acme"));
    assert!(!mine(p).reviewed);
    assert_eq!(p.offers.len(), 1);
    assert_eq!(p.offers[0].source, sid(CATALOGUE));
    assert!(p.offers[0].reviewed, "the catalogue's offer keeps its mark");
}

/// `id`'s copy, installed signed by the key `key`.
fn signed_by(id: &str, key: &str) -> InstallOrigin {
    InstallOrigin::Source {
        id: id.to_owned(),
        key_fingerprint: key.to_owned(),
    }
}

#[test]
fn a_copy_signed_by_another_key_than_its_source_has_now_has_no_publisher() {
    // `acme` removed and added again under the same id, its records now signed by `bbbb`.
    let acme = |key: &str| {
        let listed = vec![signed("1.0.0", "Acme B", false)];
        let mut s = source("acme", true, &[("notes", listed)]);
        s.root_fingerprint = key.to_owned();
        s
    };
    let index = installed(&[("notes", "1.0.0", signed_by("acme", "aaaa"))]);
    let p = &list(&[acme("bbbb")], &index)[0];
    assert_eq!(mine(p).publisher, None, "key bbbb never signed this copy");
    let p = &list(&[acme("aaaa")], &index)[0];
    assert_eq!(mine(p).publisher.as_deref(), Some("Acme B"), "the same key");
}

#[test]
fn a_catalogue_copy_signed_by_its_older_root_keeps_the_review() {
    let mut papote = catalogue(vec![signed("1.0.0", "Acme", true)]);
    papote.root_fingerprint = "bbbb".into();
    let index = installed(&[("notes", "1.0.0", signed_by(CATALOGUE, "aaaa"))]);
    let p = &list(&[papote], &index)[0];
    assert!(
        mine(p).reviewed,
        "a rotation of the catalogue's root keeps the mark"
    );
    assert_eq!(
        mine(p).publisher,
        None,
        "the publisher is the new key's record"
    );
}

#[test]
fn an_offer_takes_the_review_of_its_own_offered_version() {
    let first = source(
        "acme",
        true,
        &[("notes", vec![signed("2.0.0", "Acme", false)])],
    );
    let listed = vec![
        signed("1.1.0", "Acme", false),
        signed("1.0.0", "Acme", true),
    ];
    let p = &list(&[first, catalogue(listed)], &InstalledIndex::default())[0];
    assert_eq!(p.offers[0].version, "1.1.0");
    assert!(
        !p.offers[0].reviewed,
        "the version offered was not reviewed"
    );
}
