use super::*;
use crate::plugin::install_plan::{InstallKind, InstallProblem, PermissionDiff, PowerChanges};
use crate::plugin::refusal::PluginRef;
use crate::plugin::updates::UpdateChange;

fn offer(change: UpdateChange, security: bool) -> UpdateOffer {
    UpdateOffer {
        plugin: PluginId::parse("files").unwrap(),
        installed: "1.2.0".into(),
        offered: "1.2.1".into(),
        source: SourceId::parse("acme").unwrap(),
        security,
        change,
        active_yanked: false,
        automatic: false,
    }
}

#[test]
fn marking_follows_the_policy_and_spares_a_plan_left_for_the_person() {
    let mut offers = vec![
        offer(UpdateChange::Patch, false),
        offer(UpdateChange::Minor, false),
        offer(UpdateChange::Major, true),
    ];
    let flags = |offers: &[UpdateOffer]| offers.iter().map(|o| o.automatic).collect::<Vec<_>>();
    mark_automatic(&mut offers, PluginUpdatePolicy::PatchSecurity, |_| false);
    assert_eq!(flags(&offers), [true, false, true]);
    mark_automatic(&mut offers, PluginUpdatePolicy::AllCompatible, |_| false);
    assert_eq!(flags(&offers), [true, true, true]);
    mark_automatic(&mut offers, PluginUpdatePolicy::AllCompatible, |o| {
        o.change == UpdateChange::Minor
    });
    assert_eq!(flags(&offers), [true, false, true]);
    for policy in [PluginUpdatePolicy::Ask, PluginUpdatePolicy::Never] {
        mark_automatic(&mut offers, policy, |_| false);
        assert_eq!(flags(&offers), [false, false, false], "{policy:?}");
    }
}

fn plan() -> InstallPlan {
    InstallPlan {
        plugin: PluginId::parse("files").unwrap(),
        name: "Files".into(),
        version: "1.2.1".into(),
        kind: InstallKind::Update,
        replaces: Some("1.2.0".into()),
        checksum: "00".into(),
        permissions: PermissionDiff::default(),
        powers: PowerChanges::default(),
        conflicts: Vec::new(),
        shadowed_by_local: false,
        problems: Vec::new(),
    }
}

#[test]
fn ask_and_never_apply_nothing() {
    for policy in [PluginUpdatePolicy::Ask, PluginUpdatePolicy::Never] {
        for change in [
            UpdateChange::Patch,
            UpdateChange::Minor,
            UpdateChange::Major,
        ] {
            assert!(!policy_applies(policy, &offer(change, true)), "{policy:?}");
            assert!(!policy_applies(policy, &offer(change, false)), "{policy:?}");
        }
    }
}

#[test]
fn patch_and_security_takes_a_patch_or_a_security_fix_only() {
    let policy = PluginUpdatePolicy::PatchSecurity;
    assert!(policy_applies(policy, &offer(UpdateChange::Patch, false)));
    assert!(!policy_applies(policy, &offer(UpdateChange::Minor, false)));
    assert!(!policy_applies(policy, &offer(UpdateChange::Major, false)));
    assert!(policy_applies(policy, &offer(UpdateChange::Minor, true)));
    assert!(policy_applies(policy, &offer(UpdateChange::Major, true)));
}

#[test]
fn all_compatible_takes_every_offer() {
    let policy = PluginUpdatePolicy::AllCompatible;
    for change in [
        UpdateChange::Patch,
        UpdateChange::Minor,
        UpdateChange::Major,
    ] {
        assert!(policy_applies(policy, &offer(change, false)));
    }
}

#[test]
fn a_clean_update_plan_may_be_applied() {
    assert_eq!(left_for_the_person(&plan()), None);
}

#[test]
fn an_added_permission_always_asks() {
    let mut p = plan();
    p.permissions.added.network = vec!["https://a.example".into()];
    assert_eq!(
        left_for_the_person(&p),
        Some(LeftForThePerson::AddsPermissions)
    );
    // One that only drops a permission is fine.
    let mut p = plan();
    p.permissions.removed.network = vec!["https://a.example".into()];
    assert_eq!(left_for_the_person(&p), None);
}

#[test]
fn a_power_gained_beyond_permissions_always_asks_even_flagged_security() {
    let gains = [
        PowerChanges {
            agents_added: vec!["agents/*.md".into()],
            ..Default::default()
        },
        PowerChanges {
            note_changed: true,
            ..Default::default()
        },
        PowerChanges {
            confirm_removed: vec!["push".into()],
            ..Default::default()
        },
        PowerChanges {
            slots_added: vec!["git.commit.message".into()],
            ..Default::default()
        },
    ];
    for powers in gains {
        let mut p = plan();
        p.powers = powers.clone();
        assert_eq!(
            left_for_the_person(&p),
            Some(LeftForThePerson::GainsPowers),
            "{powers:?}"
        );
    }
    // The policy may take a major flagged `security`; the plan still holds it back.
    assert!(policy_applies(
        PluginUpdatePolicy::PatchSecurity,
        &offer(UpdateChange::Major, true)
    ));
}

#[test]
fn problems_conflicts_and_other_kinds_are_left_for_the_person() {
    let mut p = plan();
    p.problems = vec![InstallProblem::UnreadablePapoteRange { range: "?".into() }];
    assert_eq!(left_for_the_person(&p), Some(LeftForThePerson::Problems));

    let mut p = plan();
    p.conflicts = vec![PluginRef {
        id: "other".into(),
        name: None,
    }];
    assert_eq!(left_for_the_person(&p), Some(LeftForThePerson::Conflicts));

    for kind in [
        InstallKind::New,
        InstallKind::Reinstall,
        InstallKind::Downgrade,
    ] {
        let mut p = plan();
        p.kind = kind;
        assert_eq!(left_for_the_person(&p), Some(LeftForThePerson::NotAnUpdate));
    }
}

#[test]
fn the_bell_title_names_the_version_and_the_change() {
    let o = offer(UpdateChange::Patch, false);
    assert_eq!(bell_title("Files", &o), "Files updated to 1.2.1 (patch)");
    let o = offer(UpdateChange::Minor, true);
    assert_eq!(
        bell_title("Files", &o),
        "Files updated to 1.2.1 (minor, security fix)"
    );
    let o = offer(UpdateChange::Major, false);
    assert_eq!(bell_title("Files", &o), "Files updated to 1.2.1 (major)");
}
