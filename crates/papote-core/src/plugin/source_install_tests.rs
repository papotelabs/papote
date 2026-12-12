use super::*;

fn offer(version: &str, papote: Option<&str>) -> SourceOffer {
    SourceOffer {
        version: version.into(),
        papote: papote.map(Into::into),
    }
}

fn source() -> SourceId {
    SourceId::parse("acme").unwrap()
}

#[test]
fn by_default_the_highest_version_that_fits_this_papote_is_taken() {
    let offers = [
        offer("1.0.0", None),
        offer("2.0.0", Some(">=99.0.0")),
        offer("1.5.0", Some(">=0.1.0")),
    ];
    let picked = pick_version(&source(), "notes", &offers, &[], None, "0.3.0").unwrap();
    assert_eq!(picked, "1.5.0");
}

#[test]
fn when_none_fits_the_newest_is_taken_for_the_plan_to_say_why() {
    let offers = [
        offer("1.0.0", Some(">=99.0.0")),
        offer("2.0.0", Some("latest")),
    ];
    let picked = pick_version(&source(), "notes", &offers, &[], None, "0.3.0").unwrap();
    assert_eq!(picked, "2.0.0");
}

#[test]
fn a_version_asked_for_must_be_offered() {
    let offers = [offer("1.0.0", None), offer("1.1.0", None)];
    let picked = pick_version(&source(), "notes", &offers, &[], Some("1.0.0"), "0.3.0");
    assert_eq!(picked.unwrap(), "1.0.0");

    let yanked = ["1.2.0".to_owned()];
    let e = pick_version(&source(), "notes", &offers, &yanked, Some("1.2.0"), "0.3.0");
    assert_eq!(
        e.unwrap_err(),
        SourcePlanRefusal::Yanked {
            source_id: source(),
            plugin: "notes".into(),
            version: "1.2.0".into(),
        }
    );

    let e = pick_version(&source(), "notes", &offers, &[], Some("9.0.0"), "0.3.0");
    assert!(
        matches!(e, Err(SourcePlanRefusal::NotOffered { version: Some(v), .. }) if v == "9.0.0")
    );
}

/// A version asked for is a folder name of the install: one that is not semver is refused even
/// when the index lists it, before anything is downloaded.
#[test]
fn a_version_asked_for_that_is_not_semver_is_refused() {
    for bad in ["../../x", "1.0", "latest"] {
        let offers = [offer(bad, None), offer("1.0.0", None)];
        let e = pick_version(&source(), "notes", &offers, &[], Some(bad), "0.3.0");
        assert!(
            matches!(&e, Err(SourcePlanRefusal::NotOffered { version: Some(v), .. }) if v == bad),
            "{bad}: {e:?}"
        );
    }
}

#[test]
fn a_plugin_with_no_version_is_not_offered() {
    let e = pick_version(&source(), "notes", &[], &[], None, "0.3.0");
    assert!(matches!(
        e,
        Err(SourcePlanRefusal::NotOffered { version: None, .. })
    ));
}

#[test]
fn only_an_ok_or_unchecked_row_may_be_installed_from() {
    let id = source();
    assert_eq!(refusal_for_state(&id, SourceState::Ok, None), None);
    assert_eq!(refusal_for_state(&id, SourceState::Checking, None), None);
    assert!(matches!(
        refusal_for_state(&id, SourceState::Off, None),
        Some(SourcePlanRefusal::SourceOff { .. })
    ));
    assert!(matches!(
        refusal_for_state(&id, SourceState::NotConfigured, None),
        Some(SourcePlanRefusal::SourceNotConfigured { .. })
    ));
    let why = Some("signatures lapsed");
    assert_eq!(
        refusal_for_state(&id, SourceState::Expired, why),
        Some(SourcePlanRefusal::SourceExpired {
            source_id: id.clone(),
            message: "signatures lapsed".into(),
        })
    );
    assert!(matches!(
        refusal_for_state(&id, SourceState::Untrusted, None),
        Some(SourcePlanRefusal::SourceUntrusted { .. })
    ));
    assert!(matches!(
        refusal_for_state(&id, SourceState::Unreachable, None),
        Some(SourcePlanRefusal::SourceUnreachable { .. })
    ));
}

#[test]
fn a_package_must_be_the_id_and_version_its_target_names() {
    assert_eq!(check_package("notes", "1.0.0", "notes", "1.0.0"), Ok(()));
    assert_eq!(
        check_package("notes", "1.0.0", "notes", "1.0.1"),
        Err(SourcePlanRefusal::PackageMismatch {
            expected: "notes 1.0.0".into(),
            found: "notes 1.0.1".into(),
        })
    );
    assert!(check_package("notes", "1.0.0", "other", "1.0.0").is_err());
}

#[test]
fn the_refusals_are_tagged_by_reason() {
    let e = SourcePlanRefusal::SourceOff {
        source_id: source(),
    };
    let wire = serde_json::to_value(InstallRefusalData::Source(e)).unwrap();
    assert_eq!(
        wire,
        serde_json::json!({ "reason": "source-off", "source": "acme" })
    );
}
