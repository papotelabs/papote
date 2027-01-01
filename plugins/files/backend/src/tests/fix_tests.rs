//! Refusals and answers of the review's fixes: what `write`, `editor.changes`, `editor.save`,
//! `read`, the name checks and the tree say at their limits.

use super::Ws;
use crate::actions::check_name;
use crate::bases::Bases;
use crate::limits::Limits;
use crate::save::{Parts, save};
use crate::workspace::{Unit, clip, io_error, normalize};
use serde_json::{Value, json};

const MIB: usize = 1024 * 1024;

fn small_editor_limit(ws: &mut Ws) {
    ws.settings(&json!({ "maxOpenMB": 1 }));
}

#[test]
fn write_over_a_file_beyond_the_editor_limit_is_refused_like_edit() {
    let big = vec![b'a'; MIB + 1];
    let mut ws = Ws::new("fix-write-big", &[("big.txt", &big)]);
    small_editor_limit(&mut ws);
    let version = ws.version("big.txt");
    let err = ws.err("write", json!({ "path": "big.txt", "content": "x", "version": version }));
    assert!(err.contains("over maxOpenMB 1") && err.contains("nothing was changed"), "{err}");
    assert_eq!(std::fs::read(ws.path("big.txt")).unwrap(), big);
}

#[test]
fn write_over_a_binary_file_is_refused_like_edit() {
    let mut ws = Ws::new("fix-write-bin", &[("b.bin", b"a\0b")]);
    let version = ws.ok_json("read", json!({ "path": "b.bin" }))["version"].as_str().unwrap().to_owned();
    let err = ws.err("write", json!({ "path": "b.bin", "content": "text", "version": version }));
    assert!(err.contains("binary") && err.contains("nothing was changed"), "{err}");
    assert_eq!(std::fs::read(ws.path("b.bin")).unwrap(), b"a\0b");
}

#[test]
fn a_new_file_for_a_dirty_tab_is_held_as_a_proposal_not_created() {
    let mut ws = Ws::new("fix-write-dirty-new", &[]);
    ws.handler("editor.dirty", json!({ "path": "new/n.txt", "dirty": true })).unwrap();
    let answer = ws.ok_json("write", json!({ "path": "new/n.txt", "content": "hello\n" }));
    assert_eq!(answer["pending"], true);
    assert!(answer.get("created").is_none(), "{answer}");
    assert!(!ws.path("new").exists());
    let events: Vec<(String, String)> = ws
        .notes()
        .iter()
        .filter(|v| v["method"] == "view.event")
        .map(|v| {
            (
                v["params"]["name"].as_str().unwrap().to_owned(),
                v["params"]["data"]["path"].as_str().unwrap().to_owned(),
            )
        })
        .collect();
    assert_eq!(events, [("proposal".to_owned(), "new/n.txt".to_owned())]);
    let listed = ws.handler("editor.proposals", json!({ "path": "new/n.txt" })).unwrap();
    assert_eq!(listed["proposals"].as_array().unwrap().len(), 1);
}

#[test]
fn a_new_file_is_told_to_the_view_as_written() {
    let mut ws = Ws::new("fix-write-new-event", &[]);
    ws.ok_json("write", json!({ "path": "d/n.txt", "content": "x" }));
    let names: Vec<Value> = ws
        .notes()
        .iter()
        .filter(|v| v["method"] == "view.event")
        .map(|v| v["params"]["name"].clone())
        .collect();
    assert_eq!(names, [json!("disk")]);
    assert_eq!(ws.file("d/n.txt"), "x");
}

#[test]
fn editor_changes_of_a_file_beyond_the_limit_says_reload_without_reading_it() {
    let big = vec![b'a'; MIB + 1];
    let mut ws = Ws::new("fix-changes-big", &[("big.txt", &big)]);
    small_editor_limit(&mut ws);
    let answer = ws.handler("editor.changes", json!({ "path": "big.txt", "base": "000000000000" })).unwrap();
    assert_eq!(answer["reload"], true);
    assert_eq!(answer["version"], ws.version("big.txt"));
}

#[test]
fn a_save_whose_chain_ran_while_the_file_moved_is_a_conflict() {
    let ws = Ws::new("fix-save-moved", &[("a.txt", b"one\n")]);
    let base = crate::workspace::version_of(b"one\n");
    let bases = Bases::new(ws.data.join("bases"));
    let abs = ws.path("a.txt");
    let mut chain = |_: &str, _: &str| {
        std::fs::write(&abs, "someone else\n").unwrap();
        Ok(Some("ONE\n".to_owned()))
    };
    let params = json!({ "path": "a.txt", "base": base, "rev": 1, "changes": [] });
    let answer = save(&ws.server.plugin.ws, &Limits::default(), &bases, &mut Parts::default(), &params, &mut chain).unwrap();
    assert_eq!(answer, json!({ "conflict": { "version": crate::workspace::version_of(b"someone else\n") } }));
    assert_eq!(ws.file("a.txt"), "someone else\n");
}

#[test]
fn a_save_whose_chain_ran_while_the_file_vanished_is_gone() {
    let ws = Ws::new("fix-save-vanished", &[("a.txt", b"one\n")]);
    let base = crate::workspace::version_of(b"one\n");
    let bases = Bases::new(ws.data.join("bases"));
    let abs = ws.path("a.txt");
    let mut chain = |_: &str, _: &str| {
        std::fs::remove_file(&abs).unwrap();
        Ok(None)
    };
    let params = json!({ "path": "a.txt", "base": base, "rev": 1, "changes": [] });
    let answer = save(&ws.server.plugin.ws, &Limits::default(), &bases, &mut Parts::default(), &params, &mut chain).unwrap();
    assert_eq!(answer["error"]["code"], "gone");
    assert!(!abs.exists());
}

#[test]
fn a_write_over_a_read_only_file_leaves_no_temporary_file() {
    let mut ws = Ws::new("fix-readonly", &[("ro.txt", b"old\n")]);
    let version = ws.version("ro.txt");
    let mut perms = std::fs::metadata(ws.path("ro.txt")).unwrap().permissions();
    perms.set_readonly(true);
    std::fs::set_permissions(ws.path("ro.txt"), perms).unwrap();
    // Whether the rename over it works depends on the system; either way nothing is left behind.
    let _ = ws.call("write", json!({ "path": "ro.txt", "content": "new\n", "version": version }));
    let left: Vec<String> = std::fs::read_dir(&ws.root)
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .filter(|n| n.ends_with(".files-tmp"))
        .collect();
    assert!(left.is_empty(), "{left:?}");
    let mut perms = std::fs::metadata(ws.path("ro.txt")).unwrap().permissions();
    #[allow(clippy::permissions_set_readonly_false)]
    perms.set_readonly(false);
    std::fs::set_permissions(ws.path("ro.txt"), perms).unwrap();
}

#[test]
fn the_outline_of_a_minified_file_is_clipped() {
    let line = "x".repeat(5 * MIB);
    let mut ws = Ws::new("fix-outline-clip", &[("min.css", line.as_bytes())]);
    let (text, err) = ws.call("read", json!({ "path": "min.css", "outline": true }));
    assert!(!err);
    assert!(text.len() < 300_000, "{}", text.len());
    let v: Value = serde_json::from_str(&text).unwrap();
    assert!(v["first"][0]["text"].as_str().unwrap().ends_with('…'));
}

#[test]
fn a_range_with_from_and_no_to_reads_to_the_end() {
    let mut ws = Ws::new("fix-from-only", &[("a.txt", b"1\n2\n3\n4\n")]);
    let (text, err) = ws.call("read", json!({ "path": "a.txt", "from": 3 }));
    assert!(!err, "{text}");
    assert!(text.contains("lines 3-4 of 4") || text.contains("lines 3-5 of 5"), "{text}");
    assert!(text.contains("3\t3\n4\t4\n"), "{text}");
}

#[test]
fn windows_device_names_are_refused_with_or_without_an_extension() {
    let mut ws = Ws::new("fix-devices", &[]);
    for name in ["nul", "NUL.txt", "dir/Con.md", "aux", "prn.log", "com1", "COM9.txt", "lpt1", "d/Lpt9.x"] {
        let err = ws.handler("file.create", json!({ "path": name })).unwrap_err();
        assert!(err.contains("reserved device name"), "{name}: {err}");
        assert!(ws.handler("folder.create", json!({ "path": name })).is_err(), "{name}");
    }
    for name in ["console.txt", "com10", "com0", "lpt", "nully", "a.nul"] {
        assert!(ws.handler("file.create", json!({ "path": name })).is_ok(), "{name}");
    }
}

#[test]
fn a_name_no_disk_takes_is_refused_as_too_long_before_anything_is_made() {
    let mut ws = Ws::new("fix-long-name", &[]);
    for long in [format!("qa-tmp/{}.txt", "a".repeat(280)), format!("qa-tmp/{}", "a".repeat(256))] {
        for handler in ["file.create", "folder.create"] {
            let err = ws.handler(handler, json!({ "path": long })).unwrap_err();
            assert!(err.contains("too long") && err.contains("255"), "{err}");
            // The message quotes the name's start, not the whole of it.
            assert!(err.len() < 250, "{err}");
        }
    }
    assert!(!ws.path("qa-tmp").exists());
    assert!(ws.handler("file.create", json!({ "path": format!("{}.txt", "b".repeat(251)) })).is_ok());
}

#[test]
fn a_long_name_in_accents_or_other_scripts_is_left_to_the_disk_and_its_refusal_is_plain() {
    let mut ws = Ws::new("fix-long-wide", &[]);
    // 256 and 270 bytes of UTF-8, 128 and 90 UTF-16 units: NTFS takes them, ext4 and APFS do not.
    for name in ["é".repeat(128), "漢".repeat(90)] {
        assert!(check_name(&name).is_ok());
        if let Err(err) = ws.handler("file.create", json!({ "path": name })) {
            assert!(err.contains("too long") && !err.contains("os error"), "{err}");
        }
    }
    // The disk's own refusal of a name reads as the same sentence; another stays as it was.
    let refused = std::io::Error::from(std::io::ErrorKind::InvalidFilename);
    assert!(io_error(&format!("d/{}", "é".repeat(128)), &refused).starts_with("this name is too long"));
    assert!(io_error("d/a?b", &refused).starts_with("d/a?b: "));
}

#[test]
fn a_binary_file_in_find_answers_changed_as_a_result() {
    let mut ws = Ws::new("fix-find-binary", &[("b.bin", b"a\0b")]);
    let answer = ws
        .handler("editor.find", json!({ "path": "b.bin", "version": "000000000000", "query": "a" }))
        .unwrap();
    assert_eq!((&answer["matches"], &answer["done"]), (&json!([]), &json!(true)));
    assert_eq!(answer["version"], crate::workspace::version_of(b"a\0b"));
}

#[test]
fn the_children_of_a_skipped_folder_are_marked_when_it_is_expanded() {
    let mut ws = Ws::new(
        "fix-tree-inherit",
        &[
            ("node_modules/pkg/x.js", b"1"),
            ("build/out/y.js", b"2"),
            (".gitignore", b"build/\n"),
            ("src/z.rs", b"3"),
        ],
    );
    let marks = |ws: &mut Ws, path: &str| -> Vec<Value> {
        let answer = ws.handler("tree.list", json!({ "path": path })).unwrap();
        answer["entries"].as_array().unwrap().iter().map(|e| e["excluded"].clone()).collect()
    };
    assert_eq!(marks(&mut ws, "node_modules"), [json!("exclude")]);
    assert_eq!(marks(&mut ws, "node_modules/pkg"), [json!("exclude")]);
    assert_eq!(marks(&mut ws, "build/out"), [json!("gitignore")]);
    assert_eq!(marks(&mut ws, "src"), [Value::Null]);
}

#[test]
fn normalize_resolves_dots_and_refuses_what_leaves_the_folder() {
    assert_eq!(normalize("a/./b//c/../d"), Some(vec!["a", "b", "d"]));
    assert_eq!(normalize(""), Some(vec![]));
    for outside in ["..", "a/../..", "/etc", "~/x", "C:/x"] {
        assert_eq!(normalize(outside), None, "{outside}");
    }
}

#[test]
fn clip_counts_bytes_or_chars_as_asked() {
    assert_eq!(clip("abcdef", 6, Unit::Bytes), "abcdef");
    assert_eq!(clip("abcdef", 3, Unit::Bytes), "abc…");
    // `é` is two bytes: a cut inside it backs up to the character before.
    assert_eq!(clip("aéb", 2, Unit::Bytes), "a…");
    assert_eq!(clip("aéb", 3, Unit::Bytes), "aé…");
    assert_eq!(clip("aéb", 3, Unit::Chars), "aéb");
    assert_eq!(clip("aébc", 2, Unit::Chars), "aé…");
    assert_eq!(clip("", 0, Unit::Chars), "");
}
