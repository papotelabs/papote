//! `layout.rs`: the Folder setting, the page paths and the file names.

use crate::layout::{Layout, MAX_FILE_NAME_LENGTH, file_name_for, title_of};

#[test]
fn a_page_is_named_for_the_docs_folder_and_name() {
    assert_eq!(file_name_for("Project management"), "project-management");
    assert_eq!(file_name_for("  C++ / Rust: notes! "), "c-rust-notes");
    assert_eq!(file_name_for("Métadonnées"), "métadonnées");
    assert_eq!(file_name_for("Aux"), "aux-doc");
    assert_eq!(file_name_for("COM1"), "com1-doc");
    assert_eq!(file_name_for("???"), "doc");
    assert_eq!(file_name_for(&"a".repeat(100)).len(), MAX_FILE_NAME_LENGTH);
}

#[test]
fn the_folder_setting_is_a_folder_inside_the_workspace() {
    for refused in ["", "/", "/etc/wiki", "C:/wiki", "../wiki", ".papote/../../x"] {
        assert!(Layout::new("/workspace", refused).is_err(), "{refused}");
    }
    let nested = Layout::new("/workspace", ".docs/wiki/").unwrap();
    assert_eq!(nested.index_in_workspace(), ".docs/wiki.json");
    assert_eq!(nested.pages_name(), "wiki");
    let top = Layout::new("/workspace", "docs").unwrap();
    assert_eq!(top.index_in_workspace(), "docs.json");
    assert_eq!(top.in_workspace("docs/a.md"), "docs/a.md");
}

#[test]
fn a_page_path_is_a_md_file_inside_the_pages_folder() {
    let layout = Layout::new("/workspace", ".papote/wiki").unwrap();

    assert_eq!(layout.page_path(" wiki\\a\\.\\b.MD ").unwrap(), "wiki/a/b.MD");
    for refused in [
        "../README.md",
        "wiki/../x.md",
        "x.md",
        "C:/x.md",
        "/wiki/x.md",
        "wiki/x.txt",
        "wiki/.md",
        "notes/x.md",
    ] {
        assert!(layout.page_path(refused).is_err(), "{refused}");
    }
}

#[test]
fn a_page_is_titled_by_its_first_heading_or_its_file_name() {
    assert_eq!(title_of("Intro\n# Local models\n# Other", "wiki/x.md"), "Local models");
    assert_eq!(title_of("## Not a title", "wiki/notes/draft.md"), "draft");
    assert_eq!(title_of("\u{feff}# With a BOM\n", "wiki/x.md"), "With a BOM");
}
