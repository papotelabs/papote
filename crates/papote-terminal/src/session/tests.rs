//! The session's rules without a PTY: the limits, names, and what a chunk of output does.

#![allow(clippy::unwrap_used, clippy::expect_used)] // a failing unwrap is a failing test

use super::handle::clean_name;
use super::run::{Shared, State};
use super::*;
use crate::emulator::TermSize;
use crate::profiles::{ProfileId, ProfileSource};

pub(super) fn new_session(argv: Vec<String>) -> NewSession {
    NewSession {
        profile: Profile {
            id: ProfileId::new("test"),
            name: "Test".into(),
            icon: "terminal".into(),
            argv,
            env: Default::default(),
            source: ProfileSource::Custom,
        },
        cwd: std::env::temp_dir(),
        size: TermSize::new(80, 25),
        owner: Owner::Person,
        name: None,
        share: Share::None,
    }
}

#[test]
fn limits_default_to_the_settings_defaults_and_clamp_to_their_ranges() {
    let defaults = Limits::default();
    assert_eq!(defaults, defaults.clamped());
    assert_eq!(defaults.scrollback_lines, 10_000);
    let wild = Limits {
        max_sessions: 0,
        replay_bytes: usize::MAX,
        scrollback_lines: 100_000,
        log_lines: 1,
    }
    .clamped();
    assert_eq!(
        wild,
        Limits {
            max_sessions: 1,
            replay_bytes: 32 * 1024 * 1024,
            scrollback_lines: 50_000,
            log_lines: 100,
        }
    );
}

#[test]
fn a_name_is_trimmed_cut_and_empty_means_automatic() {
    assert_eq!(
        clean_name(Some("  dev server ")).as_deref(),
        Some("dev server")
    );
    assert_eq!(clean_name(Some("   ")), None);
    assert_eq!(clean_name(None), None);
    let long = "é".repeat(70);
    assert_eq!(clean_name(Some(&long)).unwrap().chars().count(), 60);
}

#[test]
fn owners_and_states_serialize_in_the_wiki_shape() {
    let conversation = papote_core::ids::ConversationId::parse("c_00000000000000000000000091");
    let agent = Owner::Agent {
        conversation: conversation.unwrap(),
    };
    assert_eq!(
        serde_json::to_value(&agent).unwrap(),
        serde_json::json!({ "kind": "agent", "conversation": "c_00000000000000000000000091" })
    );
    assert_eq!(
        serde_json::to_value(Owner::Person).unwrap(),
        serde_json::json!({ "kind": "person" })
    );
    assert_eq!(
        serde_json::to_value(SessionState::Ended { exit_code: Some(2) }).unwrap(),
        serde_json::json!({ "state": "ended", "exitCode": 2 })
    );
}

fn shared() -> Shared {
    let new = new_session(vec!["sh".into()]);
    Shared::new(State::new(&new, Limits::default()))
}

#[test]
fn output_goes_to_the_screen_the_ring_the_log_and_the_events_in_order() {
    let shared = shared();
    let mut events = shared.events.subscribe();
    shared.output(b"\x1b[32mone\x1b[0m\r\n");
    shared.output(b"two");
    let state = shared.lock();
    assert_eq!(state.ring.since(0).unwrap(), b"\x1b[32mone\x1b[0m\r\ntwo");
    assert_eq!(state.log.since(0).text, "one\ntwo");
    assert_eq!(state.emulator.screen().rows[1], "two");
    assert!(state.last_output.is_some());
    drop(state);
    let seqs: Vec<u64> = std::iter::from_fn(|| events.try_recv().ok())
        .map(|event| match event {
            SessionEvent::Output { seq, .. } => seq,
            other => panic!("{other:?}"),
        })
        .collect();
    assert_eq!(seqs, [0, 14]);
}

#[test]
fn the_session_answers_queries_only_while_no_widget_does() {
    let shared = shared();
    // A cursor position report: row 1, column 4 after "abc".
    assert_eq!(shared.output(b"abc\x1b[6n"), b"\x1b[1;4R");
    shared.lock().answerer = Answerer::Widget;
    assert_eq!(
        shared.output(b"\x1b[6n"),
        b"",
        "the widget's xterm.js answers"
    );
    shared.lock().answerer = Answerer::Session;
    assert_eq!(
        shared.output(b"x"),
        b"",
        "a query the widget saw is not answered again later"
    );
}
