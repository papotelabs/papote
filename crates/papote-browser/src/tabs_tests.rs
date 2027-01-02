use super::*;

fn ws(slug: &str) -> WorkspaceSlug {
    WorkspaceSlug::parse(slug).expect("a slug")
}

#[test]
fn two_workspaces_have_their_own_tabs_and_active_tab_and_never_reach_the_others() {
    let tabs = Tabs::default();
    let (one, two) = (ws("one"), ws("two"));
    let (one, two) = (Some(&one), Some(&two));
    let a1 = tabs.create(one, None, true).expect("a1");
    let b1 = tabs.create(two, None, true).expect("b1");
    let a2 = tabs.create(one, None, true).expect("a2");
    assert_eq!(tabs.snapshot(one), (vec![a1, a2], Some(a2)));
    assert_eq!(tabs.snapshot(two), (vec![b1], Some(b1)));
    assert_eq!(
        tabs.snapshot(None),
        (vec![], None),
        "nobody's tabs are apart"
    );
    // Numbers are the engine's: unique across workspaces.
    assert_eq!((a1, b1, a2), (TabId(1), TabId(2), TabId(3)));

    // The alias is each workspace's own active tab.
    let person = |w| tabs.resolve(w, &PageOwner::Person, false).expect("a page");
    assert_eq!(person(one), PageOwner::Tab(a2));
    assert_eq!(person(two), PageOwner::Tab(b1));

    // Activating and closing in one never moves the other's.
    assert!(tabs.activate(one, a1));
    assert_eq!(person(two), PageOwner::Tab(b1));
    assert!(tabs.remove(one, a1));
    assert_eq!(tabs.snapshot(two), (vec![b1], Some(b1)));

    // Another workspace's tab is answered as one that does not exist.
    let gone = tabs.create(two, None, false).expect("b2");
    assert!(tabs.remove(two, gone));
    for (theirs, missing) in [(b1, gone), (b1, TabId(99))] {
        assert!(!tabs.contains(one, theirs) && !tabs.contains(one, missing));
        assert!(!tabs.activate(one, theirs) && !tabs.activate(one, missing));
        assert!(!tabs.remove(one, theirs) && !tabs.remove(one, missing));
        let foreign = tabs.resolve(one, &PageOwner::Tab(theirs), true);
        let unknown = tabs.resolve(one, &PageOwner::Tab(missing), true);
        assert_eq!(
            format!("{foreign:?}").replace(&theirs.to_string(), &missing.to_string()),
            format!("{unknown:?}"),
        );
        assert!(foreign.is_err());
    }
    assert_eq!(tabs.snapshot(two), (vec![b1], Some(b1)), "left as it was");
    assert_eq!(person(one), PageOwner::Tab(a2));
}

#[test]
fn a_first_tab_is_made_in_the_workspace_that_asks() {
    let tabs = Tabs::default();
    let (one, two) = (ws("one"), ws("two"));
    tabs.create(Some(&one), None, true).expect("one's tab");
    assert_eq!(
        tabs.resolve(Some(&two), &PageOwner::Person, false)
            .expect("a look"),
        PageOwner::Person,
        "another workspace's tab is not this one's active tab"
    );
    let made = tabs
        .resolve(Some(&two), &PageOwner::Person, true)
        .expect("made");
    assert_eq!(made, PageOwner::Tab(TabId(2)));
    assert_eq!(tabs.snapshot(Some(&two)), (vec![TabId(2)], Some(TabId(2))));
}

#[test]
fn a_deleted_workspace_gives_up_its_tabs_and_only_its_own() {
    let tabs = Tabs::default();
    let (one, two) = (ws("one"), ws("two"));
    let a = tabs.create(Some(&one), None, true).expect("a");
    let b = tabs.create(Some(&two), None, true).expect("b");
    let c = tabs.create(Some(&one), None, true).expect("c");
    assert_eq!(tabs.remove_workspace(&one), vec![a, c]);
    assert_eq!(tabs.snapshot(Some(&one)), (vec![], None));
    assert!(!tabs.contains(Some(&one), a));
    assert_eq!(tabs.snapshot(Some(&two)), (vec![b], Some(b)));
    assert_eq!(tabs.remove_workspace(&one), vec![]);
    // A workspace made again under the slug starts with none, and numbers go on.
    assert_eq!(tabs.create(Some(&one), None, true).expect("d"), TabId(4));
}

#[test]
fn the_person_alias_follows_the_active_tab_and_makes_one_only_to_open() {
    let tabs = Tabs::default();
    let resolve = |owner: &PageOwner, creating| tabs.resolve(None, owner, creating).expect("ok");
    assert_eq!(resolve(&PageOwner::Person, false), PageOwner::Person);
    assert_eq!(tabs.snapshot(None).0, vec![], "nothing made by a look");
    let first = resolve(&PageOwner::Person, true);
    assert_eq!(first, PageOwner::Tab(TabId(1)));
    assert_eq!(resolve(&PageOwner::Person, false), first);
    let second = tabs.create(None, None, true).expect("a second tab");
    assert_eq!(resolve(&PageOwner::Person, false), PageOwner::Tab(second));
    let adopted = tabs.create(None, None, false).expect("a tab behind");
    assert_ne!(
        resolve(&PageOwner::Person, false),
        PageOwner::Tab(adopted),
        "a tab made in the background leaves the active one"
    );
    assert_eq!(
        resolve(&PageOwner::Tab(TabId(1)), false),
        PageOwner::Tab(TabId(1)),
        "a named tab is as it is"
    );
}

#[test]
fn closing_the_active_tab_activates_a_neighbour_and_numbers_are_not_reused() {
    let tabs = Tabs::default();
    let a = tabs.create(None, None, true).expect("a");
    let b = tabs.create(None, None, true).expect("b");
    let c = tabs.create(None, Some(a), true).expect("c, right after a");
    assert_eq!(tabs.snapshot(None), (vec![a, c, b], Some(c)));
    assert!(tabs.remove(None, c));
    assert_eq!(tabs.snapshot(None), (vec![a, b], Some(b)), "the next one");
    assert!(tabs.remove(None, b));
    assert_eq!(tabs.snapshot(None), (vec![a], Some(a)), "else the previous");
    assert!(!tabs.remove(None, b));
    assert!(tabs.activate(None, a));
    assert!(!tabs.activate(None, c));
    assert!(tabs.remove(None, a));
    assert_eq!(tabs.snapshot(None), (vec![], None));
    assert_eq!(tabs.create(None, None, true).expect("d"), TabId(4));
}

#[test]
fn the_tabs_are_at_most_twenty_for_the_whole_engine() {
    let tabs = Tabs::default();
    let (one, two) = (ws("one"), ws("two"));
    for n in 0..MAX_TABS {
        let home = if n % 2 == 0 { &one } else { &two };
        tabs.create(Some(home), None, true).expect("a tab");
    }
    let refused = tabs
        .create(Some(&one), None, true)
        .expect_err("one too many");
    let said = refused.to_string();
    assert!(
        said.contains("every workspace") && said.contains("close one"),
        "{said}"
    );
}

#[test]
fn what_was_seen_is_kept_until_forgotten() {
    let tabs = Tabs::default();
    let owner = PageOwner::Tab(TabId(1));
    assert_eq!(tabs.last_seen(&owner), Seen::default());
    let seen = Seen {
        url: "https://docs.rs/".into(),
        ..Seen::default()
    };
    tabs.remember(&owner, seen.clone());
    assert_eq!(tabs.last_seen(&owner), seen);
    tabs.forget(&owner);
    assert_eq!(tabs.last_seen(&owner), Seen::default());
}
