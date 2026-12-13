//! Hostile tests of the feed: version order, channel confusion, signatures, URLs, and the
//! cases where a feed would strand or break clients.

use super::fixtures::{base, listed, sig, win};
use super::*;

#[test]
fn prerelease_numbers_order_numerically_not_as_text() {
    let all = vec![
        win("0.3.0-beta.9", Channel::Beta),
        win("0.3.0-beta.10", Channel::Beta),
        win("0.3.0-beta.2", Channel::Beta),
    ];
    let beta = build(Channel::Beta, &all, &base(), sig).unwrap().unwrap();
    assert_eq!(beta.version, "0.3.0-beta.10");
}

#[test]
fn a_beta_newer_than_every_stable_never_reaches_stable() {
    let all = vec![
        win("0.2.0", Channel::Stable),
        win("9.0.0-beta.1", Channel::Beta),
        win("10.0.0", Channel::Beta),
    ];
    let stable = build(Channel::Stable, &all, &base(), sig).unwrap().unwrap();
    assert_eq!(stable.version, "0.2.0");
    assert!(
        stable.platforms.values().all(|p| p.url.contains("/0.2.0/")),
        "{stable:?}"
    );
}

#[test]
fn the_newest_beta_yanked_falls_back_to_stable_on_beta() {
    let mut yanked = win("0.4.0-beta.1", Channel::Beta);
    yanked.record.yanked = true;
    let all = vec![yanked, win("0.3.0", Channel::Stable)];
    let beta = build(Channel::Beta, &all, &base(), sig).unwrap().unwrap();
    assert_eq!(beta.version, "0.3.0");
}

#[test]
fn signatures_plugins_and_foreign_targets_are_never_offered_as_installers() {
    let all = vec![
        listed(
            "papote/5.0.0/Papote_5.0.0_x64-setup.exe.sig",
            Channel::Stable,
            false,
        ),
        listed(
            "plugins/wiki/9.0.0/x_9.0.0_x64-setup.exe",
            Channel::Stable,
            false,
        ),
        listed(
            "other/9.0.0/Papote_9.0.0_x64-setup.exe",
            Channel::Stable,
            false,
        ),
        listed(
            "papote/latest/Papote_9.0.0_x64-setup.exe",
            Channel::Stable,
            false,
        ),
    ];
    assert_eq!(build(Channel::Stable, &all, &base(), sig).unwrap(), None);
}

#[test]
fn the_version_offered_is_the_folders_with_every_url_in_that_folder() {
    // A file whose name claims another version than its folder: the folder is what TUF
    // signed under, and the feed must not mix the two.
    let all = vec![listed(
        "papote/1.0.0/Papote_2.0.0_x64-setup.exe",
        Channel::Stable,
        false,
    )];
    let feed = build(Channel::Stable, &all, &base(), sig).unwrap().unwrap();
    assert_eq!(feed.version, "1.0.0");
    assert!(feed.platforms["windows-x86_64"].url.contains("/1.0.0/"));
}

#[test]
fn hostile_file_names_stay_inside_targets_in_the_url() {
    for file in [
        "a#b_1.0.0_x64-setup.exe",
        "a?b_1.0.0_x64-setup.exe",
        "a%2F.._1.0.0_x64-setup.exe",
    ] {
        let url = target_url(
            &base_url("https://releases.example.test/repo/").unwrap(),
            &format!("papote/1.0.0/{file}"),
        )
        .unwrap();
        assert_eq!(url.query(), None, "{url}");
        assert_eq!(url.fragment(), None, "{url}");
        assert!(
            url.path().starts_with("/repo/targets/papote/1.0.0/"),
            "{url}"
        );
        assert_eq!(url.path_segments().unwrap().count(), 5, "{url}");
    }
}

#[test]
fn two_installers_of_one_kind_for_one_platform_pick_the_same_one_every_time() {
    let all = vec![
        win("1.0.0", Channel::Stable),
        listed(
            "papote/1.0.0/Other_1.0.0_x64-setup.exe",
            Channel::Stable,
            false,
        ),
    ];
    let mut reversed = all.clone();
    reversed.reverse();
    let a = build(Channel::Stable, &all, &base(), sig).unwrap().unwrap();
    let b = build(Channel::Stable, &reversed, &base(), sig)
        .unwrap()
        .unwrap();
    assert_eq!(a, b, "the feed depends on the listing order");
}

#[test]
fn a_blank_signature_is_never_published() {
    let all = vec![win("1.0.0", Channel::Stable)];
    let built = build(Channel::Stable, &all, &base(), |_| Some(" \n".into()));
    assert!(
        built.is_err(),
        "a feed with an empty signature: every check then fails to verify"
    );
}

#[test]
fn a_partial_release_does_not_strand_the_platforms_it_lacks() {
    let all = vec![
        win("0.3.0", Channel::Stable),
        listed(
            "papote/0.4.0/Papote_0.4.0_arm64-setup.exe",
            Channel::Stable,
            false,
        ),
    ];
    let feed = build(Channel::Stable, &all, &base(), sig).unwrap().unwrap();
    assert!(
        feed.platforms.contains_key("windows-x86_64"),
        "x64 machines get a feed naming 0.4.0 with no installer for them: {feed:?}"
    );
    // One version for all: the oldest of the platforms' newest, so x64 at 0.3.0 is never
    // offered its own installer again under 0.4.0, and arm64 still gets 0.4.0.
    assert_eq!(feed.version, "0.3.0");
    assert!(feed.platforms["windows-x86_64"].url.contains("/0.3.0/"));
    assert!(feed.platforms["windows-aarch64"].url.contains("/0.4.0/"));
}

#[test]
fn a_platform_offered_twice_takes_its_newest_installer() {
    let all = vec![
        win("0.2.0", Channel::Stable),
        win("0.3.0", Channel::Stable),
        listed(
            "papote/0.3.0/Papote_0.3.0_x64_en-US.msi",
            Channel::Stable,
            false,
        ),
        listed(
            "papote/0.4.0/Papote_0.4.0_x64_en-US.msi",
            Channel::Stable,
            false,
        ),
    ];
    let feed = build(Channel::Stable, &all, &base(), sig).unwrap().unwrap();
    assert_eq!(feed.version, "0.4.0");
    assert!(
        feed.platforms["windows-x86_64"]
            .url
            .ends_with("0.4.0_x64_en-US.msi")
    );
}

#[test]
fn a_publication_date_that_is_not_rfc3339_is_refused() {
    let mut bad = win("1.0.0", Channel::Stable);
    for date in ["last tuesday", "2026-11-01", "2026-11-01T10:00:00", ""] {
        bad.record.published = Some(date.into());
        assert!(
            build(Channel::Stable, std::slice::from_ref(&bad), &base(), sig).is_err(),
            "{date:?}"
        );
    }
    bad.record.published = Some("2026-11-01T11:00:00+01:00".into());
    let feed = build(Channel::Stable, &[bad], &base(), sig)
        .unwrap()
        .unwrap();
    assert_eq!(feed.pub_date.as_deref(), Some("2026-11-01T10:00:00Z"));
}
