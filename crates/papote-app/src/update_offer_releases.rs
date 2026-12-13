//! The installer address of a feed under the build's installers prefix (GitHub Releases):
//! exactly `<prefix>v<version>/Papote_<version>_...`, kept as it is, beside the repositories'
//! own rule.

use super::*;

const REPOSITORY: &str = "https://papotelabs.github.io/releases";
const INSTALLERS: &str = "https://github.com/papotelabs/papote/releases/download/";
const VERSION: &str = "0.1.13";
const ASSET: &str =
    "https://github.com/papotelabs/papote/releases/download/v0.1.13/Papote_0.1.13_x64-setup.exe";

fn sources() -> ReleaseSources {
    ReleaseSources {
        repositories: vec![REPOSITORY.into()],
        installers: Some(INSTALLERS.into()),
    }
}

fn url(text: &str) -> Url {
    Url::parse(text).unwrap()
}

#[test]
fn a_release_asset_of_the_offered_version_is_accepted_and_not_moved() {
    let asset = url(ASSET);
    assert_eq!(vet_release_asset(&asset, INSTALLERS, VERSION), Ok(()));
    assert_eq!(vet_installer_url_in(&asset, &sources(), VERSION), Ok(()));
    let kept = onto_repository(&asset, &sources(), REPOSITORY).unwrap();
    assert_eq!(
        kept, asset,
        "a release asset is not moved onto the repository"
    );
    let prerelease = url(&format!(
        "{INSTALLERS}v0.2.0-beta.1/Papote_0.2.0-beta.1_x64_en-US.msi"
    ));
    assert_eq!(
        vet_installer_url_in(&prerelease, &sources(), "0.2.0-beta.1"),
        Ok(())
    );
}

#[test]
fn the_offer_of_a_release_asset_is_vetted_against_the_prefix() {
    let asset = url(ASSET);
    let offer = |version, installers| Offer {
        feed_version: Some(version),
        version,
        download_url: &asset,
        base: REPOSITORY,
        installers,
    };
    assert_eq!(
        vet_offer("0.1.12", offer(VERSION, Some(INSTALLERS))),
        Ok(())
    );
    // Without the prefix, GitHub is just another host.
    assert!(vet_offer("0.1.12", offer(VERSION, None)).is_err());
    // The address names 0.1.13 while the feed offers 0.1.14.
    assert!(vet_offer("0.1.12", offer("0.1.14", Some(INSTALLERS))).is_err());
}

#[test]
fn an_address_off_the_release_or_its_layout_is_refused() {
    for bad in [
        // Another owner, another repository, another host or port.
        "https://github.com/evil/papote/releases/download/v0.1.13/Papote_0.1.13_x64-setup.exe",
        "https://github.com/papotelabs/other/releases/download/v0.1.13/Papote_0.1.13_x64-setup.exe",
        "https://api.github.com/papotelabs/papote/releases/download/v0.1.13/Papote_0.1.13_x64-setup.exe",
        "https://github.com:8443/papotelabs/papote/releases/download/v0.1.13/Papote_0.1.13_x64-setup.exe",
        "https://github.com/papotelabs/papote/releases/v0.1.13/Papote_0.1.13_x64-setup.exe",
        // Another version, or the tag without its `v`.
        "https://github.com/papotelabs/papote/releases/download/v0.1.12/Papote_0.1.12_x64-setup.exe",
        "https://github.com/papotelabs/papote/releases/download/v0.1.12/Papote_0.1.13_x64-setup.exe",
        "https://github.com/papotelabs/papote/releases/download/v0.1.13/Papote_0.1.12_x64-setup.exe",
        "https://github.com/papotelabs/papote/releases/download/v0.1.13/Papote_0.1.130_x64-setup.exe",
        "https://github.com/papotelabs/papote/releases/download/0.1.13/Papote_0.1.13_x64-setup.exe",
        "https://github.com/papotelabs/papote/releases/download/v0.1.13-beta.1/Papote_0.1.13_x64-setup.exe",
        // Not Papote's installer, or no file at all.
        "https://github.com/papotelabs/papote/releases/download/v0.1.13/evil.exe",
        "https://github.com/papotelabs/papote/releases/download/v0.1.13/Papote_0.1.13_",
        "https://github.com/papotelabs/papote/releases/download/v0.1.13/",
        "https://github.com/papotelabs/papote/releases/download/v0.1.13",
        "https://github.com/papotelabs/papote/releases/download/",
        // Extra segments.
        "https://github.com/papotelabs/papote/releases/download/v0.1.13/x/Papote_0.1.13_x64-setup.exe",
        "https://github.com/papotelabs/papote/releases/download/v0.1.13/Papote_0.1.13_x64-setup.exe/",
        "https://github.com/papotelabs/papote/releases/download/a/v0.1.13/Papote_0.1.13_x64-setup.exe",
        // Encoded separators, or any encoding.
        "https://github.com/papotelabs/papote/releases/download/v0.1.13/Papote_0.1.13_%2F..%2Fx.exe",
        "https://github.com/papotelabs/papote/releases/download/v0.1.13/Papote_0.1.13_%5cx.exe",
        "https://github.com/papotelabs/papote/releases/download/v0.1.13%2FPapote_0.1.13_x64-setup.exe",
        "https://github.com/papotelabs/papote/releases/download/v0.1.13/Papote_0.1.13_x64%2Dsetup.exe",
        // Not https, credentials, query or fragment.
        "http://github.com/papotelabs/papote/releases/download/v0.1.13/Papote_0.1.13_x64-setup.exe",
        "https://u:p@github.com/papotelabs/papote/releases/download/v0.1.13/Papote_0.1.13_x64-setup.exe",
        "https://u@github.com/papotelabs/papote/releases/download/v0.1.13/Papote_0.1.13_x64-setup.exe",
        "https://github.com/papotelabs/papote/releases/download/v0.1.13/Papote_0.1.13_x64-setup.exe?x=1",
        "https://github.com/papotelabs/papote/releases/download/v0.1.13/Papote_0.1.13_x64-setup.exe#x",
        // GitHub's asset host itself: only reached through GitHub's redirect.
        "https://release-assets.githubusercontent.com/papotelabs/papote/releases/download/v0.1.13/Papote_0.1.13_x64-setup.exe",
    ] {
        let address = url(bad);
        // What `accept` does: moved (or kept), then vetted once by `vet_offer`.
        let offered = onto_repository(&address, &sources(), REPOSITORY).and_then(|kept| {
            vet_offer(
                "0.1.12",
                Offer {
                    feed_version: Some(VERSION),
                    version: VERSION,
                    download_url: &kept,
                    base: REPOSITORY,
                    installers: Some(INSTALLERS),
                },
            )
        });
        let err = offered.unwrap_err();
        assert!(err.contains("refused"), "{bad}: {err}");
        assert!(
            vet_installer_url_in(&address, &sources(), VERSION).is_err(),
            "{bad}"
        );
    }
}

#[test]
fn without_the_prefix_a_release_asset_is_refused() {
    let only_repository = ReleaseSources::from(vec![REPOSITORY.to_string()]);
    let err = onto_repository(&url(ASSET), &only_repository, REPOSITORY).unwrap_err();
    assert!(err.contains("github.com"), "{err}");
}

#[test]
fn the_repositorys_own_installers_stay_accepted_beside_the_prefix() {
    let in_repository = url(&format!(
        "{REPOSITORY}/targets/papote/0.1.13/Papote_0.1.13_x64-setup.exe"
    ));
    let moved = onto_repository(&in_repository, &sources(), REPOSITORY).unwrap();
    assert_eq!(moved, in_repository);
    assert_eq!(
        vet_installer_url_in(&in_repository, &sources(), VERSION),
        Ok(())
    );
}
