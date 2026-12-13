//! The feed with an installers prefix (`feed --installer-base`): each installer at
//! `<prefix>v<version>/<file>`, GitHub Releases' layout, and only what Papote's updater accepts
//! there.

use super::fixtures::{listed, sig, win};
use super::*;

const GITHUB: &str = "https://github.com/papotelabs/papote/releases/download/";

fn github() -> Downloads {
    Downloads::Releases(installers_base(GITHUB).unwrap())
}

#[test]
fn installers_are_written_under_the_prefix_by_tag() {
    let all = vec![
        win("0.1.13", Channel::Stable),
        win("0.2.0-beta.1", Channel::Beta),
    ];
    let stable = build(Channel::Stable, &all, &github(), sig)
        .unwrap()
        .unwrap();
    assert_eq!(
        stable.platforms["windows-x86_64"].url,
        "https://github.com/papotelabs/papote/releases/download/v0.1.13/Papote_0.1.13_x64-setup.exe"
    );
    assert_eq!(
        stable.platforms["windows-x86_64"].signature,
        "sig of papote/0.1.13/Papote_0.1.13_x64-setup.exe",
        "the signature is still the repository's .sig"
    );
    let beta = build(Channel::Beta, &all, &github(), sig).unwrap().unwrap();
    assert_eq!(
        beta.platforms["windows-x86_64"].url,
        "https://github.com/papotelabs/papote/releases/download/v0.2.0-beta.1/Papote_0.2.0-beta.1_x64-setup.exe"
    );
}

#[test]
fn a_file_the_updater_would_refuse_there_is_an_error() {
    for file in [
        "Papote 1.0.0_x64-setup.exe",
        "Papote_1.0.0_x64-a%2Fb-setup.exe",
        "papote_1.0.0_x64-setup.exe",
        "Papote_1.0.1_x64-setup.exe",
        "Other_1.0.0_x64-setup.exe",
    ] {
        let all = vec![listed(
            &format!("papote/1.0.0/{file}"),
            Channel::Stable,
            false,
        )];
        let refused = build(Channel::Stable, &all, &github(), sig)
            .map(|f| f.map(|f| f.version))
            .expect_err(file);
        assert!(
            refused.to_string().contains("Papote_1.0.0_"),
            "{file}: {refused}"
        );
    }
}

#[test]
fn the_installer_base_is_vetted_as_the_apps_build_vets_it() {
    for bad in [
        "http://github.com/papotelabs/papote/releases/download/",
        "https://github.com/papotelabs/papote/releases/download",
        "https://github.com/papotelabs/papote/releases/download/?x=1",
        "https://github.com/papotelabs/papote/releases/download/#x",
        "https://u:p@github.com/papotelabs/papote/releases/download/",
        "not a url/",
    ] {
        assert!(installers_base(bad).is_err(), "{bad}");
    }
    assert_eq!(installers_base(GITHUB).unwrap(), GITHUB);
}
