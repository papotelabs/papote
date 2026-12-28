use super::*;
use crate::event::Fields;
use papote_plugin_sdk::ids::new_id;
use papote_plugin_support::stored_file::is_temp_of;

/// A new empty folder of its own under the system's temporary folder.
fn scratch() -> PathBuf {
    let dir = std::env::temp_dir().join(format!("papote-calendar-{}", new_id("t")));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn one() -> Book {
    let mut book = Book::default();
    let f = Fields {
        title: "A".into(),
        date: "2026-12-19".into(),
        start: None,
        end: None,
        note: None,
        repeat: None,
    };
    book.add("ev_1".into(), f).unwrap();
    book
}

#[test]
fn a_missing_file_is_an_empty_calendar() {
    let dir = scratch();
    let store = Store::new(&dir);
    assert_eq!(store.load().unwrap(), Loaded::Missing);
    assert_eq!(store.load().unwrap().version(), NO_FILE);
    assert_eq!(store.load_for_change().unwrap(), Book::default());
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn a_save_is_read_back_with_its_version_and_leaves_no_temporary_file() {
    let dir = scratch();
    std::fs::write(dir.join(".events.json.w_old.tmp"), "half").unwrap();
    let store = Store::new(&dir);
    let version = store.save(&one()).unwrap();
    match store.load().unwrap() {
        Loaded::Read { book, version: read } => {
            assert_eq!(book, one());
            assert_eq!(read, version);
        }
        other => panic!("{other:?}"),
    }
    let names: Vec<String> = std::fs::read_dir(&dir)
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    assert_eq!(names, [FILE]);
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn an_unreadable_file_is_never_changed() {
    let dir = scratch();
    let store = Store::new(&dir);
    for (text, says) in [
        ("not json".to_owned(), "not valid JSON"),
        (r#"{ "version": 7 }"#.to_owned(), "newer version of the Calendar plugin (format 7)"),
        ("x".repeat(MAX_FILE as usize + 1), "larger than 1 MiB"),
    ] {
        std::fs::write(dir.join(FILE), &text).unwrap();
        match store.load().unwrap() {
            Loaded::Unreadable { reason, version } => {
                assert!(reason.contains(says), "{reason}");
                assert_eq!(version, version_of(text.as_bytes()));
            }
            other => panic!("{other:?}"),
        }
        let e = store.load_for_change().unwrap_err();
        assert!(e.contains(SHOWN) && e.contains(says), "{e}");
    }
    std::fs::write(dir.join(FILE), [0xff, 0xfe]).unwrap();
    assert!(matches!(store.load().unwrap(), Loaded::Unreadable { reason, .. } if reason.contains("UTF-8")));
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn a_file_that_would_be_too_large_is_not_written() {
    let dir = scratch();
    let store = Store::new(&dir);
    let mut book = Book::default();
    let note = "n".repeat(crate::event::MAX_NOTE);
    for i in 0..600 {
        let f = Fields {
            title: "A".into(),
            date: "2026-12-19".into(),
            start: None,
            end: None,
            note: Some(note.clone()),
            repeat: None,
        };
        book.add(format!("ev_{i}"), f).unwrap();
    }
    assert!(store.save(&book).unwrap_err().contains("larger than 1 MiB"));
    assert_eq!(store.load().unwrap(), Loaded::Missing);
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn a_folder_that_cannot_be_opened_is_an_error() {
    let dir = scratch();
    // The file's name is a folder: opening it to read fails other than "not found" on every system.
    std::fs::create_dir(dir.join(FILE)).unwrap();
    let store = Store::new(&dir);
    let read = store.load();
    let write = store.save(&one());
    assert!(read.is_err() || matches!(read, Ok(Loaded::Unreadable { .. })), "{read:?}");
    assert!(write.unwrap_err().contains("could not write"));
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn temporary_names_are_recognised() {
    assert!(is_temp_of(".events.json.w_1.tmp", FILE));
    assert!(!is_temp_of("events.json", FILE));
    assert!(!is_temp_of(".events.json", FILE));
    assert!(!is_temp_of(".other.json.w.tmp", FILE));
}
