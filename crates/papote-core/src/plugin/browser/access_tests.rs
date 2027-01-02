use super::*;
use futures_util::task::ArcWake;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

fn conv(n: &str) -> ConversationId {
    ConversationId::parse(&format!("c_01ARZ3NDEKTSV4RRFFQ69G5FA{n}")).expect("an id")
}

const TAB: TabId = TabId(3);

fn forever(access: &TabAccess, who: &ConversationId, level: AccessLevel) {
    access
        .share(TAB, who, level, "docs.rs", ShareDuration::UntilStopped)
        .expect("shared");
}

#[test]
fn a_share_covers_its_level_and_its_site_only() {
    let access = TabAccess::default();
    let a = conv("V");
    assert_eq!(
        access.check(&a, TAB, AccessLevel::Read, "docs.rs"),
        Err(AccessRefusal::NoShare { tab: TAB })
    );
    forever(&access, &a, AccessLevel::Read);
    assert_eq!(access.check(&a, TAB, AccessLevel::Read, "docs.rs"), Ok(()));
    assert_eq!(
        access.check(&a, TAB, AccessLevel::Control, "docs.rs"),
        Err(AccessRefusal::ReadOnly { tab: TAB }),
        "read refuses what acts on the page"
    );
    let moved = access.check(&a, TAB, AccessLevel::Read, "evil.example");
    assert_eq!(
        moved,
        Err(AccessRefusal::SiteChanged {
            tab: TAB,
            site: "docs.rs".into()
        })
    );
    assert_eq!(
        access.level_of(&a, TAB),
        None,
        "going to another site ended it"
    );
}

#[test]
fn whether_a_share_covers_an_address_is_asked_without_ending_it() {
    let access = TabAccess::default();
    let (a, b) = (conv("V"), conv("W"));
    forever(&access, &a, AccessLevel::Read);
    assert!(access.covers(&a, TAB, "https://Docs.rs/tokio"));
    assert!(!access.covers(&b, TAB, "https://docs.rs/"), "not b's share");
    assert!(
        !access.covers(&a, TabId(4), "https://docs.rs/"),
        "not that tab"
    );
    assert!(!access.covers(&a, TAB, "https://evil.example/"));
    assert!(!access.covers(&a, TAB, "about:blank"));
    assert_eq!(access.level_of(&a, TAB), Some(AccessLevel::Read), "kept");
}

#[test]
fn several_conversations_read_but_one_controls() {
    let access = TabAccess::default();
    let (a, b) = (conv("V"), conv("W"));
    forever(&access, &a, AccessLevel::Read);
    forever(&access, &b, AccessLevel::Read);
    forever(&access, &a, AccessLevel::Control);
    let second = access.share(
        TAB,
        &b,
        AccessLevel::Control,
        "docs.rs",
        ShareDuration::Turn,
    );
    assert_eq!(second, Err(AccessRefusal::ControllerBusy { tab: TAB }));
    assert_eq!(access.controller_of(TAB), Some(a.clone()));
    assert_eq!(
        access.level_of(&b, TAB),
        Some(AccessLevel::Read),
        "a refused upgrade leaves the read share"
    );
    // The controller sharing again at control keeps its place; releasing frees it.
    forever(&access, &a, AccessLevel::Control);
    assert_eq!(access.release(&a, Some(TAB)), vec![TAB]);
    assert!(
        access
            .share(
                TAB,
                &b,
                AccessLevel::Control,
                "docs.rs",
                ShareDuration::Turn
            )
            .is_ok()
    );
}

#[test]
fn the_person_unsharing_also_forgets_the_site_permission() {
    let access = TabAccess::default();
    let a = conv("V");
    forever(&access, &a, AccessLevel::Control);
    access.allow_site(&a, "docs.rs", AccessLevel::Control);
    // An agent's own release keeps it: it asked to give the tab back, not to be refused.
    access.release(&a, None);
    assert_eq!(access.site_level(&a, "docs.rs"), Some(AccessLevel::Control));
    forever(&access, &a, AccessLevel::Control);
    assert_eq!(access.unshare(TAB, Some(&a)), 1);
    assert_eq!(access.site_level(&a, "docs.rs"), None);
    assert_eq!(access.level_of(&a, TAB), None);
}

#[test]
fn a_site_permission_keeps_the_highest_level() {
    let access = TabAccess::default();
    let a = conv("V");
    access.allow_site(&a, "docs.rs", AccessLevel::Control);
    access.allow_site(&a, "docs.rs", AccessLevel::Read);
    assert_eq!(access.site_level(&a, "docs.rs"), Some(AccessLevel::Control));
    assert_eq!(access.site_level(&a, "other.org"), None);
    assert_eq!(access.site_level(&conv("W"), "docs.rs"), None);
}

#[test]
fn a_turn_share_ends_with_the_turn_and_an_ended_conversation_loses_everything() {
    let access = TabAccess::default();
    let (a, b) = (conv("V"), conv("W"));
    access
        .share(TAB, &a, AccessLevel::Read, "docs.rs", ShareDuration::Turn)
        .expect("shared");
    access
        .share(
            TabId(4),
            &a,
            AccessLevel::Read,
            "docs.rs",
            ShareDuration::UntilStopped,
        )
        .expect("shared");
    access.allow_site(&a, "docs.rs", AccessLevel::Read);
    forever(&access, &b, AccessLevel::Read);
    access.end_turn(&a);
    assert_eq!(access.held_by(&a), vec![(TabId(4), AccessLevel::Read)]);
    access.end_conversation(&a);
    assert!(access.held_by(&a).is_empty());
    assert_eq!(access.site_level(&a, "docs.rs"), None);
    assert_eq!(
        access.level_of(&b, TAB),
        Some(AccessLevel::Read),
        "another's stays"
    );
}

#[test]
fn closing_a_tab_ends_its_shares_and_lists_none() {
    let access = TabAccess::default();
    let a = conv("V");
    forever(&access, &a, AccessLevel::Read);
    assert_eq!(access.shares_of(TAB).len(), 1);
    access.forget_tab(TAB);
    assert!(access.shares_of(TAB).is_empty());
}

/// Counts how often it was woken.
#[derive(Default)]
struct Woken(AtomicUsize);

impl ArcWake for Woken {
    fn wake_by_ref(arc_self: &Arc<Self>) {
        arc_self.0.fetch_add(1, Ordering::SeqCst);
    }
}

#[test]
fn a_revoked_share_wakes_the_call_that_waits_on_it() {
    let access = TabAccess::default();
    let a = conv("V");
    forever(&access, &a, AccessLevel::Control);
    let woken = Arc::new(Woken::default());
    let waker = futures_util::task::waker(woken.clone());
    let mut cx = Context::from_waker(&waker);
    let mut waiting = std::pin::pin!(access.revoked(&a, TAB));
    // Nothing ended yet: the wait stays open until the person revokes.
    assert_eq!(waiting.as_mut().poll(&mut cx), Poll::Pending);
    assert_eq!(woken.0.load(Ordering::SeqCst), 0);
    // Another conversation's revocation wakes it to look again, and it stays pending.
    forever(&access, &conv("W"), AccessLevel::Read);
    access.end_conversation(&conv("W"));
    assert_eq!(woken.0.load(Ordering::SeqCst), 1);
    assert_eq!(waiting.as_mut().poll(&mut cx), Poll::Pending);
    access.unshare(TAB, None);
    assert_eq!(woken.0.load(Ordering::SeqCst), 2);
    assert_eq!(waiting.as_mut().poll(&mut cx), Poll::Ready(()));
    // No share at all: resolves at once.
    let none = conv("X");
    let mut idle = std::pin::pin!(access.revoked(&none, TAB));
    assert_eq!(idle.as_mut().poll(&mut cx), Poll::Ready(()));
}

#[test]
fn a_share_lowered_to_read_wakes_the_control_call_but_not_a_read_one() {
    let access = TabAccess::default();
    let a = conv("V");
    forever(&access, &a, AccessLevel::Control);
    let woken = Arc::new(Woken::default());
    let waker = futures_util::task::waker(woken.clone());
    let mut cx = Context::from_waker(&waker);
    let mut clicking = std::pin::pin!(access.below(&a, TAB, AccessLevel::Control));
    let mut reading = std::pin::pin!(access.below(&a, TAB, AccessLevel::Read));
    assert_eq!(clicking.as_mut().poll(&mut cx), Poll::Pending);
    assert_eq!(reading.as_mut().poll(&mut cx), Poll::Pending);
    // The person lowers it: both wake, the click ends, the read goes on.
    forever(&access, &a, AccessLevel::Read);
    assert_eq!(woken.0.load(Ordering::SeqCst), 2);
    assert_eq!(clicking.as_mut().poll(&mut cx), Poll::Ready(()));
    assert_eq!(reading.as_mut().poll(&mut cx), Poll::Pending);
    // A first share replaces nothing, so it wakes nobody.
    forever(&access, &conv("W"), AccessLevel::Read);
    assert_eq!(woken.0.load(Ordering::SeqCst), 2);
    // Read only now: a control call resolves at once.
    let mut late = std::pin::pin!(access.below(&a, TAB, AccessLevel::Control));
    assert_eq!(late.as_mut().poll(&mut cx), Poll::Ready(()));
}
