//! Reading a file up to its cap, and replacing it whole.

use papote_plugin_sdk::{ids::new_id, version_of};
use std::path::{Path, PathBuf};

use super::*;

const SHOWN: &str = ".papote/x/x.json";

/// A fresh folder, removed when it goes out of scope.
struct Scratch(PathBuf);

impl std::ops::Deref for Scratch {
    type Target = Path;

    fn deref(&self) -> &Path {
        &self.0
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn scratch() -> Scratch {
    let dir = std::env::temp_dir().join(format!("papote-stored-file-{}", new_id("t")));
    std::fs::create_dir_all(&dir).unwrap();
    Scratch(dir)
}

#[test]
fn a_missing_file_is_missing() {
    let dir = scratch();
    assert_eq!(read_text(&dir.join("x.json"), SHOWN), Ok(Content::Missing));
}

#[test]
fn a_file_that_cannot_be_opened_is_an_error_naming_it() {
    let dir = scratch();
    let failed = read_text(&dir, SHOWN).unwrap_err();
    // A folder opens on Unix (and fails to read) but not on Windows (it fails to open).
    assert!(failed.starts_with(&format!("could not open {SHOWN}: ")) || failed.starts_with(&format!("could not read {SHOWN}: ")), "{failed}");
}

#[test]
fn the_text_comes_with_the_version_of_its_bytes() {
    let dir = scratch();
    std::fs::write(dir.join("x.json"), "{\"a\": 1}\n").unwrap();
    assert_eq!(read_text(&dir.join("x.json"), SHOWN), Ok(Content::Text { text: "{\"a\": 1}\n".into(), version: version_of(b"{\"a\": 1}\n") }));
}

#[test]
fn a_file_of_exactly_the_cap_is_read_and_one_byte_more_is_too_large() {
    let dir = scratch();
    let exact = vec![b'a'; MAX_FILE as usize];
    std::fs::write(dir.join("x.json"), &exact).unwrap();
    assert!(matches!(read_text(&dir.join("x.json"), SHOWN), Ok(Content::Text { .. })));
    let over = vec![b'a'; MAX_FILE as usize + 1];
    std::fs::write(dir.join("x.json"), &over).unwrap();
    assert_eq!(read_text(&dir.join("x.json"), SHOWN), Ok(Content::Unreadable { reason: "it is larger than 1 MiB".into(), version: version_of(&over) }));
}

#[test]
fn a_file_that_is_not_utf8_is_unreadable_with_its_version() {
    let dir = scratch();
    std::fs::write(dir.join("x.json"), [0xff, 0xfe, b'a']).unwrap();
    assert_eq!(
        read_text(&dir.join("x.json"), SHOWN),
        Ok(Content::Unreadable { reason: "it is not UTF-8 text".into(), version: version_of(&[0xff, 0xfe, b'a']) })
    );
}

#[test]
fn a_replace_writes_the_whole_file_and_leaves_no_temporary_file() {
    let dir = scratch();
    replace(&dir, "x.json", "first and long").unwrap();
    replace(&dir, "x.json", b"second").unwrap();
    assert_eq!(std::fs::read_to_string(dir.join("x.json")).unwrap(), "second");
    assert_eq!(std::fs::read_dir(&*dir).unwrap().count(), 1);
}

#[test]
fn a_replace_removes_the_stale_temporary_files_of_that_file_only() {
    let dir = scratch();
    std::fs::write(dir.join(".x.json.w_dead.tmp"), "half").unwrap();
    std::fs::write(dir.join(".y.json.w_dead.tmp"), "half").unwrap();
    std::fs::write(dir.join("notes.txt"), "mine").unwrap();
    replace(&dir, "x.json", "{}").unwrap();
    let mut names: Vec<String> = std::fs::read_dir(&*dir).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().into_owned()).collect();
    names.sort();
    assert_eq!(names, [".y.json.w_dead.tmp", "notes.txt", "x.json"]);
}

#[test]
fn a_replace_in_a_missing_folder_fails() {
    let dir = scratch();
    assert!(replace(&dir.join("absent"), "x.json", "{}").is_err());
}

#[test]
fn temporary_names_are_recognised() {
    assert!(is_temp_of(".x.json.w_1.tmp", "x.json"));
    assert!(!is_temp_of("x.json", "x.json"));
    assert!(!is_temp_of(".x.json", "x.json"));
    assert!(!is_temp_of(".other.json.w.tmp", "x.json"));
}
