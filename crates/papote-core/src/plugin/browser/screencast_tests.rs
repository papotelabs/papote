use super::*;
use crate::ids::{ConversationId, WorkspaceSlug};
use crate::not_found::NotFoundReason;
use crate::plugin::view_ref::ViewRef;

const CONV: &str = "c_01HZX3K9Q4M7T2B8C5D6E7F8G9";

fn settings(w: u32, h: u32) -> CastSettings {
    CastSettings::new(w, h, None).expect("valid settings")
}

fn frame(pacer: &mut Pacer, session: i64) -> Vec<CastAction> {
    pacer.frame(session, Arc::from("anVwZWc="), FrameMeta::default())
}

/// The frames sent, as (stream, number).
fn sent(actions: &[CastAction]) -> Vec<(u64, u64)> {
    actions
        .iter()
        .filter_map(|a| match a {
            CastAction::Send(s, f) => Some((s.0, f.number)),
            _ => None,
        })
        .collect()
}

fn acked(actions: &[CastAction]) -> Vec<i64> {
    actions
        .iter()
        .filter_map(|a| match a {
            CastAction::AckBrowser(s) => Some(*s),
            _ => None,
        })
        .collect()
}

const A: StreamId = StreamId(1);
const B: StreamId = StreamId(2);

#[test]
fn settings_are_bounded_and_quality_defaults() {
    let s = settings(1280, 800);
    assert_eq!(s.quality, DEFAULT_QUALITY);
    for (w, h, q) in [(15, 800, None), (1280, 2161, None), (3841, 800, None)] {
        assert!(matches!(
            CastSettings::new(w, h, q),
            Err(BrowserFailure::Invalid(_))
        ));
    }
    assert!(CastSettings::new(1280, 800, Some(0)).is_err());
    assert!(CastSettings::new(1280, 800, Some(101)).is_err());
    assert_eq!(
        settings(800, 600).widest(CastSettings::new(640, 900, Some(90)).unwrap()),
        CastSettings::new(800, 900, Some(90)).unwrap()
    );
}

#[test]
fn a_following_stream_asks_a_viewport_in_css_pixels_within_a_pages_bounds() {
    assert_eq!(settings(1280, 800).viewport, None);
    let follows = |w, h, ratio| settings(w, h).following(ratio).viewport;
    assert_eq!(
        follows(1786, 1726, 2.0),
        Some(Size {
            width: 893,
            height: 863
        })
    );
    assert_eq!(
        follows(1000, 700, 1.5),
        Some(Size {
            width: 667,
            height: 467
        })
    );
    // A bad ratio counts as 1; a tiny or huge box is held to a page's bounds.
    for bad in [0.0, -2.0, f64::NAN, f64::INFINITY] {
        assert_eq!(
            follows(900, 600, bad),
            Some(Size {
                width: 900,
                height: 600
            })
        );
    }
    assert_eq!(
        follows(100, 100, 1.0),
        Some(Size {
            width: 320,
            height: 240
        })
    );
    assert_eq!(
        follows(3840, 2160, 0.5),
        Some(Size {
            width: 3840,
            height: 2160
        })
    );
    let wide = settings(800, 600)
        .following(1.0)
        .widest(settings(640, 900).following(1.0));
    assert_eq!(
        wide.viewport,
        Some(Size {
            width: 800,
            height: 900
        })
    );
    let one = settings(800, 600).widest(settings(640, 900).following(1.0));
    assert_eq!(
        one.viewport,
        Some(Size {
            width: 640,
            height: 900
        })
    );
}

#[test]
fn nothing_is_cast_until_a_page_is_open_and_watched() {
    let mut p = Pacer::default();
    assert_eq!(p.join(A, settings(800, 600)), vec![]);
    assert_eq!(
        p.attached(),
        vec![
            CastAction::Live(A, true),
            CastAction::Start(settings(800, 600))
        ]
    );
    let mut q = Pacer::default();
    assert_eq!(q.attached(), vec![]);
    assert_eq!(
        q.join(A, settings(800, 600)),
        vec![CastAction::Start(settings(800, 600))]
    );
}

#[test]
fn the_cast_stops_with_its_last_viewer() {
    let mut p = Pacer::default();
    p.attached();
    p.join(A, settings(800, 600));
    p.join(B, settings(400, 300));
    assert_eq!(p.leave(A), vec![CastAction::Start(settings(400, 300))]);
    assert_eq!(p.leave(B), vec![CastAction::Stop]);
    assert!(!p.watched());
    // A frame of the stopped cast is acknowledged and sent to nobody.
    assert_eq!(frame(&mut p, 7), vec![CastAction::AckBrowser(7)]);
}

#[test]
fn a_viewer_takes_the_next_frame_only_after_acknowledging_its_last() {
    let mut p = Pacer::default();
    p.attached();
    p.join(A, settings(800, 600));
    let first = frame(&mut p, 1);
    assert_eq!(sent(&first), vec![(1, 1)]);
    assert_eq!(
        acked(&first),
        vec![1],
        "taken, so the browser may draw the next"
    );
    // Frame 2 comes before A acknowledged 1: kept, the browser not acknowledged.
    let second = frame(&mut p, 1);
    assert!(sent(&second).is_empty());
    assert!(acked(&second).is_empty());
    // A third, still in flight: the latest replaces frame 2; both wait.
    assert_eq!(frame(&mut p, 1), vec![]);
    // An acknowledgement of another frame changes nothing.
    assert_eq!(p.ack(A, 2), Some(vec![]));
    // A draws frame 1: it gets the latest (3, never 2) and the browser both acknowledgements.
    let after = p.ack(A, 1).expect("A watches");
    assert_eq!(sent(&after), vec![(1, 3)]);
    assert_eq!(acked(&after), vec![1, 1]);
    // Nothing new: an acknowledgement sends nothing again.
    assert_eq!(p.ack(A, 3), Some(vec![]));
    assert_eq!(p.ack(B, 3), None, "B does not watch");
}

#[test]
fn a_slow_viewer_never_holds_up_a_fast_one() {
    let mut p = Pacer::default();
    p.attached();
    p.join(A, settings(800, 600));
    p.join(B, settings(800, 600));
    assert_eq!(sent(&frame(&mut p, 1)), vec![(1, 1), (2, 1)]);
    p.ack(A, 1);
    let next = frame(&mut p, 1);
    assert_eq!(sent(&next), vec![(1, 2)], "B still holds frame 1");
    assert_eq!(acked(&next), vec![1]);
    // B catches up with the latest, never with frames it missed.
    p.ack(A, 2);
    frame(&mut p, 1);
    assert_eq!(sent(&p.ack(B, 1).expect("B")), vec![(2, 3)]);
}

#[test]
fn a_viewer_that_joins_gets_the_latest_frame_at_once() {
    let mut p = Pacer::default();
    p.attached();
    p.join(A, settings(800, 600));
    frame(&mut p, 1);
    let joined = p.join(B, settings(800, 600));
    assert_eq!(sent(&joined), vec![(2, 1)]);
}

#[test]
fn the_held_frame_is_released_when_its_slow_viewer_leaves() {
    let mut p = Pacer::default();
    p.attached();
    p.join(A, settings(800, 600));
    p.join(B, settings(800, 600));
    frame(&mut p, 1);
    p.ack(A, 1);
    frame(&mut p, 1); // to A
    assert!(acked(&frame(&mut p, 1)).is_empty(), "both hold a frame");
    // B leaves holding frame 1: nobody is free yet, so the browser still waits.
    assert!(acked(&p.leave(B)).is_empty());
    let a = p.ack(A, 2).expect("A");
    assert_eq!(sent(&a), vec![(1, 3)]);
    assert_eq!(acked(&a), vec![1]);
}

#[test]
fn a_page_that_closes_and_opens_again_is_cast_again() {
    let mut p = Pacer::default();
    p.attached();
    p.join(A, settings(800, 600));
    frame(&mut p, 1);
    assert_eq!(p.detached(), vec![CastAction::Live(A, false)]);
    assert!(!p.live());
    assert_eq!(p.detached(), vec![], "told once");
    // The new page starts a new cast; A's unacknowledged frame is forgotten.
    assert_eq!(
        p.attached(),
        vec![
            CastAction::Live(A, true),
            CastAction::Start(settings(800, 600))
        ]
    );
    assert_eq!(sent(&frame(&mut p, 1)), vec![(1, 2)]);
}

fn workspace(slug: &str) -> WorkspaceSlug {
    WorkspaceSlug::parse(slug).expect("a slug")
}

fn view() -> ViewRef {
    ViewRef::parse("shell.tab:browser").expect("a view")
}

fn conversation() -> PageOwner {
    PageOwner::Conversation(ConversationId::parse(CONV).expect("an id"))
}

fn facts() -> WatchFacts {
    WatchFacts {
        added: true,
        granted: true,
        acts_for_person: Ok(true),
        conversation: Some(Some(workspace("dev"))),
    }
}

fn judge(page: &PageOwner, facts: &WatchFacts) -> Result<(), WatchRefusal> {
    may_watch(&workspace("dev"), "browser", &view(), page, facts)
}

#[test]
fn the_browser_tab_watches_the_person_and_its_workspaces_agents() {
    assert_eq!(judge(&PageOwner::Person, &facts()), Ok(()));
    assert_eq!(judge(&conversation(), &facts()), Ok(()));
    // The person's page needs no conversation.
    let none = WatchFacts {
        conversation: None,
        ..facts()
    };
    assert_eq!(judge(&PageOwner::Person, &none), Ok(()));
}

#[test]
fn a_view_that_may_not_see_a_page_is_refused() {
    let refused = |f: WatchFacts, page: &PageOwner| match judge(page, &f) {
        Err(WatchRefusal::Refused(why)) => why,
        other => panic!("should be refused, got {other:?}"),
    };
    let why = refused(
        WatchFacts {
            granted: false,
            ..facts()
        },
        &PageOwner::Person,
    );
    assert!(why.contains("not granted the browser"), "{why}");
    let why = refused(
        WatchFacts {
            acts_for_person: Ok(false),
            ..facts()
        },
        &PageOwner::Person,
    );
    assert!(why.contains("does not act for the person"), "{why}");
    let unknown = judge(
        &conversation(),
        &WatchFacts {
            conversation: None,
            ..facts()
        },
    );
    assert_eq!(
        unknown,
        Err(WatchRefusal::NotFound(
            NotFoundReason::UnknownConversation,
            format!("conversation {CONV}")
        ))
    );
    // Another workspace's conversation, or one outside any, is refused as one that does not
    // exist: the answer never tells this workspace's view that it does.
    for home in [Some(workspace("other")), None] {
        let foreign = WatchFacts {
            conversation: Some(home.clone()),
            ..facts()
        };
        assert_eq!(judge(&conversation(), &foreign), unknown, "{home:?}");
    }
    assert!(matches!(
        judge(
            &PageOwner::Person,
            &WatchFacts {
                added: false,
                ..facts()
            }
        ),
        Err(WatchRefusal::NotFound(NotFoundReason::NotAdded, _))
    ));
    assert!(matches!(
        judge(
            &PageOwner::Person,
            &WatchFacts {
                acts_for_person: Err("the plugin declares no view shell.tab:forged".into()),
                ..facts()
            }
        ),
        Err(WatchRefusal::Invalid(_))
    ));
}
