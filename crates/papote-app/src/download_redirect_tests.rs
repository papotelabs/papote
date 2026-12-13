//! Tests of [`super`]: the one redirect followed (GitHub's release asset to its asset host)
//! and the many refused. The policy on a real download is tested in `updater_download_tests`.

use super::*;

const INSTALLERS: &str = "https://github.com/papotelabs/papote/releases/download/";

fn url(text: &str) -> Url {
    Url::parse(text).unwrap()
}

/// The request the updater makes for Papote 0.1.13's installer under [`INSTALLERS`].
fn asset() -> Url {
    url(&format!("{INSTALLERS}v0.1.13/Papote_0.1.13_x64-setup.exe"))
}

fn follows(next: &str, previous: &[Url]) -> Result<(), String> {
    may_follow(&url(next), previous, Some(INSTALLERS))
}

#[test]
fn githubs_redirect_of_a_release_asset_is_followed() {
    for host in ASSET_HOSTS {
        let next = format!("https://{host}/github-production-release-asset/1?sp=r&sig=x");
        assert_eq!(follows(&next, &[asset()]), Ok(()), "{host}");
    }
    // A second hop between asset hosts, within the limit.
    let hop = url("https://objects.githubusercontent.com/a");
    assert_eq!(
        follows(
            "https://release-assets.githubusercontent.com/b",
            &[asset(), hop]
        ),
        Ok(())
    );
}

#[test]
fn a_redirect_anywhere_else_is_refused() {
    for next in [
        "http://release-assets.githubusercontent.com/a",
        "https://evil.test/a",
        "https://github.com/papotelabs/papote/releases/download/v0.1.12/x.exe",
        "https://release-assets.githubusercontent.com.evil.test/a",
        "https://evil.githubusercontent.com/a",
        "https://githubusercontent.com/a",
        "https://release-assets.githubusercontent.com:8443/a",
        "https://user:pw@release-assets.githubusercontent.com/a",
        "https://user@objects.githubusercontent.com/a",
        "https://127.0.0.1/a",
        "ftp://release-assets.githubusercontent.com/a",
    ] {
        let refused = follows(next, &[asset()]).unwrap_err();
        assert!(refused.contains("not to GitHub"), "{next}: {refused}");
    }
}

#[test]
fn a_feed_or_a_repository_never_redirects() {
    let next = "https://release-assets.githubusercontent.com/a";
    for first in [
        "https://papotelabs.github.io/releases/updater/stable/latest.json",
        "https://papotelabs.github.io/releases/targets/papote/0.1.13/Papote_0.1.13_x64-setup.exe",
        "https://github.com/someone/else/releases/download/v0.1.13/Papote_0.1.13_x64-setup.exe",
        "http://github.com/papotelabs/papote/releases/download/v0.1.13/x.exe",
    ] {
        let refused = follows(next, &[url(first)]).unwrap_err();
        assert!(refused.contains("do not redirect"), "{first}: {refused}");
    }
    // Without an installers prefix (the release test), nothing redirects.
    let refused = may_follow(&url(next), &[asset()], None).unwrap_err();
    assert!(refused.contains("do not redirect"), "{refused}");
    assert!(may_follow(&url(next), &[], Some(INSTALLERS)).is_err());
}

#[test]
fn too_many_redirects_are_refused() {
    let hop = url("https://objects.githubusercontent.com/a");
    let mut previous = vec![asset()];
    previous.extend(std::iter::repeat_n(hop, MAX_REDIRECTS));
    let refused = follows("https://objects.githubusercontent.com/b", &previous).unwrap_err();
    assert!(refused.contains("redirects"), "{refused}");
}
