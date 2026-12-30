//! The instruction texts a reply was sent ([`crate::sent`]): handed by the shell with `sent.keep`,
//! told by `sent.info`, shown read-only through `sent.open` and `sent.read`.

use super::Ws;
use crate::editor::PART_BYTES;
use crate::sent::{KEPT, MAX_TEXT_BYTES};
use crate::workspace::version_of;
use serde_json::json;

/// A fingerprint's shape: 40 hex digits ending in `n`'s.
fn fingerprint(n: usize) -> String {
    format!("{n:040x}")
}

fn state(ws: &mut Ws, fingerprint: &str) -> String {
    let info = ws.handler("sent.info", json!({ "fingerprint": fingerprint })).unwrap();
    info["state"].as_str().unwrap().to_owned()
}

#[test]
fn a_text_handed_is_opened_read_only_in_buffer_mode() {
    let mut ws = Ws::new("sent-open", &[]);
    let fp = fingerprint(1);
    assert_eq!(state(&mut ws, &fp), "unknown");
    let kept = ws
        .handler("sent.keep", json!({ "fingerprint": fp, "text": "# Rules\n\nAnswer plainly.\n" }))
        .unwrap();
    assert_eq!(kept, json!({ "stored": true }));
    assert_eq!(
        ws.handler("sent.info", json!({ "fingerprint": fp })).unwrap(),
        json!({ "state": "kept", "size": 25 })
    );

    let opened = ws.handler("sent.open", json!({ "path": fp })).unwrap();
    assert_eq!(opened["text"], "# Rules\n\nAnswer plainly.\n");
    assert_eq!((opened["mode"].as_str(), opened["readOnly"].as_bool()), (Some("buffer"), Some(true)));
    assert_eq!(
        (opened["lines"].as_u64(), opened["eol"].as_str(), opened["encoding"].as_str()),
        (Some(4), Some("\n"), Some("utf-8"))
    );
    assert_eq!(opened["version"], version_of(b"# Rules\n\nAnswer plainly.\n"));

    let part = ws
        .handler("sent.read", json!({ "path": fp, "version": opened["version"], "from": 3, "to": 9 }))
        .unwrap();
    assert_eq!(
        (part["text"].as_str(), part["from"].as_u64(), part["to"].as_u64()),
        (Some("Answer plainly.\n"), Some(3), Some(4))
    );
    assert!(
        ws.handler("sent.read", json!({ "path": fp, "version": "000000000000", "from": 1, "to": 2 }))
            .unwrap_err()
            .starts_with("changed")
    );
    // Nothing of it is a file of the workspace.
    assert_eq!(std::fs::read_dir(&ws.root).unwrap().count(), 0);
}

#[test]
fn a_text_is_kept_as_given_and_shown_with_the_editors_line_ends() {
    let mut ws = Ws::new("sent-crlf", &[]);
    let fp = fingerprint(2);
    ws.handler("sent.keep", json!({ "fingerprint": fp, "text": "one\r\ntwo\r\n" })).unwrap();
    assert_eq!(std::fs::read(ws.data.join("sent").join(format!("{fp}.txt"))).unwrap(), b"one\r\ntwo\r\n");
    let opened = ws.handler("sent.open", json!({ "path": fp })).unwrap();
    assert_eq!((opened["text"].as_str(), opened["eol"].as_str()), (Some("one\ntwo\n"), Some("\r\n")));
}

#[test]
fn a_text_stays_across_a_restart_of_the_component() {
    let mut ws = Ws::new("sent-restart", &[]);
    let fp = fingerprint(3);
    ws.handler("sent.keep", json!({ "fingerprint": fp, "text": "kept" })).unwrap();
    let data = ws.data.clone();
    ws.server = papote_plugin_sdk::Server::new(crate::plugin::Files::new(crate::workspace::Workspace::new(&ws.root), &data));
    assert_eq!(ws.handler("sent.open", json!({ "path": fp })).unwrap()["text"], "kept");
}

#[test]
fn a_reply_without_a_kept_text_is_told_apart_from_a_text_files_never_had() {
    let mut ws = Ws::new("sent-none", &[]);
    let (none, never) = (fingerprint(4), fingerprint(5));
    assert_eq!(
        ws.handler("sent.keep", json!({ "fingerprint": none, "text": null })).unwrap(),
        json!({ "stored": false })
    );
    assert_eq!(state(&mut ws, &none), "not-stored");
    assert_eq!(state(&mut ws, &never), "unknown");
    assert!(ws.handler("sent.open", json!({ "path": none })).unwrap_err().contains("not kept"));
    assert!(ws.handler("sent.open", json!({ "path": never })).unwrap_err().contains("not kept"));

    // A text handed later wins; a later `null` does not take it away: it is that fingerprint's text.
    ws.handler("sent.keep", json!({ "fingerprint": none, "text": "found" })).unwrap();
    assert_eq!(state(&mut ws, &none), "kept");
    assert_eq!(
        ws.handler("sent.keep", json!({ "fingerprint": none, "text": null })).unwrap(),
        json!({ "stored": true })
    );
    assert_eq!(ws.handler("sent.open", json!({ "path": none })).unwrap()["text"], "found");
}

#[test]
fn only_a_fingerprint_names_a_text() {
    let mut ws = Ws::new("sent-names", &[("a.txt", b"one\n")]);
    let upper = fingerprint(10).replace('a', "A");
    for bad in [
        "",
        "abc",
        "../../a.txt",
        "a.txt",
        upper.as_str(),
        &format!("{}0", fingerprint(1)),
        &format!("../{}", &fingerprint(1)[3..]),
    ] {
        assert!(ws.handler("sent.keep", json!({ "fingerprint": bad, "text": "x" })).is_err(), "{bad}");
        assert!(ws.handler("sent.info", json!({ "fingerprint": bad })).is_err(), "{bad}");
        assert!(ws.handler("sent.open", json!({ "path": bad })).is_err(), "{bad}");
    }
    let fp = fingerprint(6);
    // `text` is the text or null, and nothing else is taken.
    assert!(ws.handler("sent.keep", json!({ "fingerprint": fp })).is_err());
    assert!(ws.handler("sent.keep", json!({ "fingerprint": fp, "text": 7 })).is_err());
    assert!(ws.handler("sent.keep", json!({ "fingerprint": fp, "text": "x", "path": "a.txt" })).is_err());
    assert_eq!(state(&mut ws, &fp), "unknown");
    assert!(!ws.data.join("sent").exists());
    assert_eq!(ws.file("a.txt"), "one\n");
}

#[test]
fn a_text_too_large_is_refused() {
    let mut ws = Ws::new("sent-large", &[]);
    let fp = fingerprint(7);
    let large = "x".repeat(MAX_TEXT_BYTES + 1);
    assert!(
        ws.handler("sent.keep", json!({ "fingerprint": fp, "text": large }))
            .unwrap_err()
            .contains("too large to show: over 4 MB")
    );
    assert_eq!(state(&mut ws, &fp), "unknown");
}

#[test]
fn a_large_text_is_read_in_parts() {
    let mut ws = Ws::new("sent-parts", &[]);
    let fp = fingerprint(8);
    // Over `open`'s inline size: 60,000 lines of 10 bytes.
    let text: String = (0..60_000).map(|i| format!("line {i:04}\n")).collect();
    ws.handler("sent.keep", json!({ "fingerprint": fp, "text": text })).unwrap();
    let opened = ws.handler("sent.open", json!({ "path": fp })).unwrap();
    assert!(opened.get("text").is_none());
    assert_eq!(opened["lines"], 60_001);
    let part = ws
        .handler("sent.read", json!({ "path": fp, "version": opened["version"], "from": 1, "to": 60_001 }))
        .unwrap();
    assert_eq!(part["to"], 60_001);
    assert_eq!(part["text"].as_str().unwrap(), text);
}

#[test]
fn a_first_line_over_a_part_is_cut_at_a_character_and_named() {
    let mut ws = Ws::new("sent-long-line", &[]);
    let fp = fingerprint(9);
    // One line of 1.2 MB whose byte at 1 MiB is inside an `é`, then two short ones.
    let long = format!("a{}", "é".repeat(600_000));
    let text = format!("{long}\nsecond\nthird");
    ws.handler("sent.keep", json!({ "fingerprint": fp, "text": text })).unwrap();
    let opened = ws.handler("sent.open", json!({ "path": fp })).unwrap();
    assert!(opened.get("text").is_none());
    assert_eq!(opened["lines"], 3);
    let read = |ws: &mut Ws, from: usize| {
        ws.handler("sent.read", json!({ "path": fp, "version": opened["version"], "from": from, "to": 3 }))
            .unwrap()
    };

    let first = read(&mut ws, 1);
    let start = first["text"].as_str().unwrap();
    assert_eq!(
        (first["from"].as_u64(), first["to"].as_u64(), first["cut"].as_u64()),
        (Some(1), Some(1), Some(1))
    );
    // The part's 1 MiB at most, back to a whole character, then the ellipsis of a cut line.
    assert_eq!(start.len(), PART_BYTES - 1 + "…".len());
    assert!(start.ends_with("é…") && long.starts_with(start.trim_end_matches('…')));

    // The lines after it come whole, with no `cut`; a line that fits is never cut.
    let rest = read(&mut ws, 2);
    assert_eq!((rest["text"].as_str(), rest["to"].as_u64()), (Some("second\nthird"), Some(3)));
    assert!(rest.get("cut").is_none());
}

#[test]
fn a_later_line_over_a_part_waits_for_a_read_of_its_own() {
    let mut ws = Ws::new("sent-later-line", &[]);
    let fp = fingerprint(11);
    let text = format!("first\n{}\nlast", "x".repeat(PART_BYTES + 10));
    ws.handler("sent.keep", json!({ "fingerprint": fp, "text": text })).unwrap();
    let opened = ws.handler("sent.open", json!({ "path": fp })).unwrap();
    let mut read = |from: usize| {
        ws.handler("sent.read", json!({ "path": fp, "version": opened["version"], "from": from, "to": 3 }))
            .unwrap()
    };
    let first = read(1);
    assert_eq!((first["text"].as_str(), first["to"].as_u64()), (Some("first"), Some(1)));
    assert!(first.get("cut").is_none());
    let second = read(2);
    assert_eq!((second["to"].as_u64(), second["cut"].as_u64()), (Some(2), Some(2)));
    assert_eq!(second["text"].as_str().unwrap().len(), PART_BYTES + "…".len());
    assert_eq!(read(3)["text"], "last");
}

#[test]
fn the_oldest_entries_go_and_the_one_just_handed_never_does() {
    let mut ws = Ws::new("sent-trim", &[]);
    for n in 0..KEPT + 8 {
        let fp = fingerprint(100 + n);
        // Texts and markers count alike.
        let text = if n % 2 == 0 { json!(format!("text {n}")) } else { json!(null) };
        ws.handler("sent.keep", json!({ "fingerprint": fp, "text": text })).unwrap();
        assert_ne!(state(&mut ws, &fp), "unknown", "entry {n} was dropped as it was kept");
        assert!(std::fs::read_dir(ws.data.join("sent")).unwrap().count() <= KEPT);
    }
}
