//! Hostile tests of vetting an offer: a feed that offers the running version, an older one, a
//! crafted version string, versions that disagree, or an installer outside https.

use super::*;

const RUNNING: &str = "1.0.0";

/// The release repository this build was compiled with.
const BASE: &str = "https://r.example.test/repo";

fn url(text: &str) -> Url {
    Url::parse(text).unwrap()
}

fn installer(v: &str) -> Url {
    url(&format!(
        "https://r.example.test/repo/targets/papote/{v}/Papote_{v}_x64-setup.exe"
    ))
}

/// An offer of `v`, the feed's field and the parsed version agreeing, from `address`.
fn offer<'a>(v: &'a str, address: &'a Url) -> Offer<'a> {
    Offer {
        feed_version: Some(v),
        version: v,
        download_url: address,
        base: BASE,
        installers: None,
    }
}

/// The verdict of a Papote at `running` on an offer of `v` from an address naming no version.
fn verdict_from(running: &str, v: &str) -> Result<(), String> {
    vet_offer(
        running,
        offer(
            v,
            &url("https://r.example.test/repo/targets/papote/setup.exe"),
        ),
    )
}

/// [`verdict_from`] the running version [`RUNNING`].
fn verdict(v: &str) -> Result<(), String> {
    verdict_from(RUNNING, v)
}

#[test]
fn a_newer_version_is_accepted() {
    let address = installer("1.0.1");
    assert_eq!(vet_offer(RUNNING, offer("1.0.1", &address)), Ok(()));
    assert_eq!(verdict("2.0.0-beta.1"), Ok(()));
    assert_eq!(verdict("v1.1.0"), Ok(()), "Tauri's leading v");
}

#[test]
fn the_same_version_is_refused_as_not_newer() {
    let err = verdict("1.0.0").unwrap_err();
    assert!(err.contains("not newer"), "{err}");
}

#[test]
fn an_older_version_is_refused() {
    for v in ["0.9.9", "0.0.1", "1.0.0-rc.9", "1.0.0-0"] {
        let err = verdict(v).unwrap_err();
        assert!(err.contains("not newer"), "{v}: {err}");
    }
}

#[test]
fn a_prerelease_orders_by_semver() {
    assert!(verdict_from("0.9.0", "1.0.0-0").is_ok());
    assert!(verdict_from("1.0.0-beta.2", "1.0.0-beta.10").is_ok());
    assert!(verdict_from("1.0.0-beta.10", "1.0.0-beta.2").is_err());
    assert!(verdict_from("1.0.0-0", "1.0.0").is_ok());
}

#[test]
fn build_metadata_does_not_make_a_version_newer() {
    let err = verdict("1.0.0+build").unwrap_err();
    assert!(err.contains("not newer"), "{err}");
    assert!(verdict("1.0.1+build.5").is_ok());
}

#[test]
fn crafted_version_strings_are_refused() {
    let long = format!("2.0.0-{}", "a".repeat(10_000));
    let huge = format!("{}.0.0", "9".repeat(40));
    for v in [
        "01.0.0",
        "1.0",
        "1",
        "",
        " 2.0.0",
        "2.0.0 ",
        "vv2.0.0",
        "V2.0.0",
        "2.0.0\0",
        "latest",
        "2.0.0-",
        "2.0.0+",
        "≥2.0.0",
        long.as_str(),
        huge.as_str(),
    ] {
        let err = verdict(v).unwrap_err();
        assert!(err.contains("refused"), "{v:?}: {err}");
        assert!(err.len() < 300, "a crafted version is echoed whole: {v:?}");
    }
}

#[test]
fn a_feed_field_that_disagrees_with_the_parsed_version_is_refused() {
    let address = url("https://r.example.test/repo/targets/papote/setup.exe");
    for feed in [Some("0.9.0"), Some("2.0.1"), Some("not a version")] {
        let offer = Offer {
            feed_version: feed,
            version: "2.0.0",
            download_url: &address,
            base: BASE,
            installers: None,
        };
        assert!(vet_offer(RUNNING, offer).is_err(), "{feed:?}");
    }
    let no_field = Offer {
        feed_version: None,
        version: "2.0.0",
        download_url: &address,
        base: BASE,
        installers: None,
    };
    assert!(vet_offer(RUNNING, no_field).is_ok());
}

#[test]
fn an_installer_of_another_version_is_refused() {
    for address in [
        // An old signed build under a new number.
        "https://r.example.test/repo/targets/papote/0.9.0/Papote_0.9.0_x64-setup.exe",
        "https://r.example.test/repo/targets/papote/2.0.0/Papote_0.9.0_x64-setup.exe",
        "https://r.example.test/repo/targets/papote/0.9.0/Papote_2.0.0_x64-setup.exe",
        "https://r.example.test/repo/targets/papote/x/Papote_1.0.0_x64-setup.exe",
    ] {
        let address = url(address);
        let err = vet_offer(RUNNING, offer("2.0.0", &address)).unwrap_err();
        assert!(err.contains("another version"), "{address}: {err}");
    }
}

#[test]
fn an_installer_name_that_states_no_version_says_nothing() {
    for address in [
        "https://r.example.test/repo/targets/papote/setup.exe",
        "https://r.example.test/repo/targets/papote/latest/Papote_x64.exe",
        "https://r.example.test/repo/targets/papote/papote/",
    ] {
        let address = url(address);
        assert_eq!(
            vet_offer(RUNNING, offer("2.0.0", &address)),
            Ok(()),
            "{address}"
        );
    }
}

#[test]
fn an_installer_outside_https_is_refused() {
    for address in [
        "http://r.example.test/papote/2.0.0/Papote_2.0.0_x64-setup.exe",
        "file:///C:/Papote_2.0.0_x64-setup.exe",
        "ftp://r.example.test/setup.exe",
    ] {
        let address = url(address);
        let err = vet_offer(RUNNING, offer("2.0.0", &address)).unwrap_err();
        assert!(err.contains("not https"), "{address}: {err}");
        assert!(vet_installer_url(&address, BASE).is_err());
    }
}

#[test]
fn a_running_version_that_is_not_semver_refuses_everything() {
    assert!(verdict_from("dev", "9.0.0").is_err());
}

#[test]
fn an_installer_on_another_origin_is_refused() {
    for address in [
        "https://evil.example.test/repo/targets/papote/2.0.0/Papote_2.0.0_x64-setup.exe",
        "https://r.example.test.evil.test/repo/targets/papote/2.0.0/Papote_2.0.0_x64-setup.exe",
        "https://r.example.test:8443/repo/targets/papote/2.0.0/Papote_2.0.0_x64-setup.exe",
        "https://user:pw@r.example.test/repo/targets/papote/2.0.0/Papote_2.0.0_x64-setup.exe",
        "https://127.0.0.1/repo/targets/papote/2.0.0/Papote_2.0.0_x64-setup.exe",
    ] {
        let address = url(address);
        let err = vet_offer(RUNNING, offer("2.0.0", &address)).unwrap_err();
        assert!(
            err.contains("not Papote's release repository"),
            "{address}: {err}"
        );
    }
}

#[test]
fn an_installer_outside_the_installers_folder_is_refused() {
    for address in [
        "https://r.example.test/targets/papote/2.0.0/Papote_2.0.0_x64-setup.exe",
        "https://r.example.test/repo/targets/other/Papote_2.0.0_x64-setup.exe",
        "https://r.example.test/repo/targets/papote",
        "https://r.example.test/repo/targets/papote/",
        "https://r.example.test/repo/targets/papote/../../x/Papote_2.0.0_x64-setup.exe",
        "https://r.example.test/repo/targets/papote/%2e%2e/%2e%2e/Papote_2.0.0_x64-setup.exe",
        "https://r.example.test/repo/targets/papote/..%2F..%2FPapote_2.0.0_x64-setup.exe",
        "https://r.example.test/repo/targets/papote/..%5c..%5cPapote_2.0.0_x64-setup.exe",
        r"https://r.example.test/repo/targets/papote\..\..\Papote_2.0.0_x64-setup.exe",
        "https://r.example.test/repository/targets/papote/2.0.0/Papote_2.0.0_x64-setup.exe",
    ] {
        let address = url(address);
        let err = vet_offer(RUNNING, offer("2.0.0", &address)).unwrap_err();
        assert!(err.contains("installers folder"), "{address}: {err}");
    }
}

#[test]
fn the_installers_folder_follows_the_base_spelling() {
    let address = installer("2.0.0");
    for base in [
        "https://R.EXAMPLE.TEST/repo",
        "https://r.example.test:443/repo/",
    ] {
        assert_eq!(vet_installer_url(&address, base), Ok(()), "{base}");
    }
    let root = url("https://r.example.test/targets/papote/2.0.0/Papote_2.0.0_x64-setup.exe");
    assert_eq!(vet_installer_url(&root, "https://r.example.test"), Ok(()));
}
