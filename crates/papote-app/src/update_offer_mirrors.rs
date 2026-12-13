//! The installer address of a feed read from one of several repositories (mirrors of one
//! folder): it must be under one of them, and the download comes from the one read.

use super::*;
use crate::update_source::NO_REPOSITORY;

const NAMED: &str = "https://papotelabs.test/releases";
const BY_IP: &str = "https://192.0.2.7/releases";

fn list() -> ReleaseSources {
    vec![NAMED.to_string(), BY_IP.to_string()].into()
}

/// The version every installer of these tests is.
const VERSION: &str = "1.2.0";

fn url(text: &str) -> Url {
    Url::parse(text).unwrap()
}

const INSTALLER: &str = "targets/papote/1.2.0/Papote_1.2.0_x64-setup.exe";

#[test]
fn the_feed_of_a_mirror_names_the_other_and_the_download_stays_on_the_mirror() {
    let announced = url(&format!("{NAMED}/{INSTALLER}"));
    let moved = onto_repository(&announced, &list(), BY_IP).unwrap();
    assert_eq!(moved.as_str(), format!("{BY_IP}/{INSTALLER}"));
    // Read from the repository it names: unchanged.
    let same = onto_repository(&announced, &list(), NAMED).unwrap();
    assert_eq!(same, announced);
}

#[test]
fn mirrors_at_different_paths_and_ports_keep_the_installer_path() {
    let repos = ReleaseSources::from(vec![
        "https://a.test".to_string(),
        "https://b.test:8443/mirror/papote".to_string(),
    ]);
    let announced = url("https://a.test/targets/papote/1.2.0/Papote_1.2.0_x64-setup.exe?x=1");
    let moved = onto_repository(&announced, &repos, &repos.repositories[1]).unwrap();
    assert_eq!(
        moved.as_str(),
        "https://b.test:8443/mirror/papote/targets/papote/1.2.0/Papote_1.2.0_x64-setup.exe?x=1"
    );
    vet_installer_url(&moved, &repos.repositories[1]).unwrap();
}

#[test]
fn an_announced_address_outside_every_repository_is_refused() {
    for bad in [
        format!("https://evil.test/releases/{INSTALLER}"),
        format!("http://papotelabs.test/releases/{INSTALLER}"),
        format!("https://user:pw@papotelabs.test/releases/{INSTALLER}"),
        format!("https://papotelabs.test/{INSTALLER}"),
        format!("https://papotelabs.test:8443/releases/{INSTALLER}"),
        format!("{NAMED}/targets/other/x.exe"),
        format!("{NAMED}/targets/papote/"),
        format!("{NAMED}/targets/papote/a%2F..%2F..%2Fx.exe"),
        format!("{BY_IP}/targets/papote/a%5cx.exe"),
    ] {
        let err = onto_repository(&url(&bad), &list(), BY_IP).unwrap_err();
        assert!(err.contains("refused"), "{bad}: {err}");
    }
}

#[test]
fn a_host_outside_the_list_is_named_in_the_refusal() {
    let err = onto_repository(
        &url("https://evil.test/targets/papote/x.exe"),
        &list(),
        NAMED,
    )
    .unwrap_err();
    assert!(err.contains("evil.test"), "{err}");
}

#[test]
fn the_download_is_vetted_against_every_repository() {
    let on_mirror = url(&format!("{BY_IP}/{INSTALLER}"));
    assert_eq!(vet_installer_url_in(&on_mirror, &list(), VERSION), Ok(()));
    let elsewhere = url(&format!("https://evil.test/releases/{INSTALLER}"));
    assert!(vet_installer_url_in(&elsewhere, &list(), VERSION).is_err());
    assert_eq!(
        vet_installer_url_in(&on_mirror, &Vec::new().into(), VERSION).unwrap_err(),
        NO_REPOSITORY
    );
}
