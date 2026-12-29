//! The write through a staging file: a name of its own, never a file already there.

use super::TempDir;
use crate::fsio::replace_file;
use crate::layout::{DEFAULT_FOLDER, Layout};

#[test]
fn a_write_never_touches_a_fixed_tmp_name_and_leaves_no_staging_file() {
    let dir = TempDir::new();
    let layout = Layout::new(dir.path(), DEFAULT_FOLDER).unwrap();
    let file = dir.path().join("sub").join("page.md");
    std::fs::create_dir_all(file.parent().unwrap()).unwrap();
    // What an older version, or someone else, left at the old fixed name stays as it is.
    let squatter = dir.path().join("sub").join("page.md.tmp");
    std::fs::write(&squatter, "not the wiki's").unwrap();
    replace_file(&layout, &file, b"one").unwrap();
    replace_file(&layout, &file, b"two").unwrap();
    assert_eq!(std::fs::read_to_string(&file).unwrap(), "two");
    assert_eq!(std::fs::read_to_string(&squatter).unwrap(), "not the wiki's");
    let mut names: Vec<String> = std::fs::read_dir(file.parent().unwrap())
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    assert_eq!(names, ["page.md", "page.md.tmp"]);
}

#[test]
fn a_failed_rename_removes_its_staging_file() {
    let dir = TempDir::new();
    let layout = Layout::new(dir.path(), DEFAULT_FOLDER).unwrap();
    // A folder is where the file should go: the rename fails.
    let file = dir.path().join("page.md");
    std::fs::create_dir(&file).unwrap();
    std::fs::write(file.join("keep"), "x").unwrap();
    assert!(replace_file(&layout, &file, b"data").unwrap_err().contains("failed to replace"));
    let leftovers: Vec<_> = std::fs::read_dir(dir.path())
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .filter(|n| n.ends_with(".tmp"))
        .collect();
    assert!(leftovers.is_empty(), "{leftovers:?}");
}
