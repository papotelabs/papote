// A broken test setup panics: that is a failing test.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use super::*;

#[test]
fn the_command_lines_folders_are_derived_rows_with_ids_of_their_own() {
    let tmp = tempfile::tempdir().unwrap();
    let there = tmp.path().join("there");
    std::fs::create_dir_all(there.join("a")).unwrap();
    std::fs::write(there.join("a/plugin.json"), "{}").unwrap();
    let gone = tmp.path().join("gone");
    let rows = derived_rows(
        &[there, gone],
        &SourcesFile::default(),
        &FolderReads::default(),
    );
    let shown: Vec<_> = rows
        .iter()
        .map(|r| (r.id.as_str(), r.derived, r.state, r.plugin_count))
        .collect();
    assert_eq!(
        shown,
        [
            ("command-line", true, SourceState::Ok, Some(1)),
            ("command-line-2", true, SourceState::Unreachable, None),
        ]
    );
}

#[test]
fn a_folder_holds_one_plugin_or_several() {
    let tmp = tempfile::tempdir().unwrap();
    assert_eq!(count_plugins(&tmp.path().join("missing")), None);
    assert_eq!(count_plugins(tmp.path()), Some(0));
    std::fs::write(tmp.path().join("plugin.json"), "{}").unwrap();
    assert_eq!(count_plugins(tmp.path()), Some(1));
}

#[test]
fn a_rows_last_checked_is_when_its_folder_was_last_read() {
    let tmp = tempfile::tempdir().unwrap();
    let (read, unread) = (tmp.path().join("read"), tmp.path().join("unread"));
    std::fs::create_dir_all(&read).unwrap();
    std::fs::create_dir_all(&unread).unwrap();
    let reads = FolderReads::default();
    reads.read(&read, Timestamp(5));
    reads.read(&read, Timestamp(9));
    let rows = derived_rows(&[read, unread], &SourcesFile::default(), &reads);
    let checked: Vec<_> = rows.iter().map(|r| r.last_checked).collect();
    assert_eq!(checked, [Some(Timestamp(9)), None]);
}

fn saved(id: &str, address: &str) -> SavedSource {
    let mut source = SavedSource::catalogue();
    source.id = SourceId::parse(id).unwrap();
    source.kind = SourceKind::LocalFolder;
    source.address = Some(address.to_owned());
    source
}

#[test]
fn a_saved_folder_written_as_a_network_path_is_not_read_at_start() {
    let file = SourcesFile {
        sources: vec![
            saved("net", r"\\host\share\plugins"),
            saved("verbatim", r"\\?\UNC\host\share"),
            saved("slashes", "//host/share"),
            saved("here", "C:/plugins"),
        ],
        ..SourcesFile::default()
    };
    assert_eq!(saved_folders(&file), [PathBuf::from("C:/plugins")]);
}

#[test]
fn a_row_written_as_a_network_path_is_unreachable_and_says_why() {
    let rows = derived_rows(
        &[PathBuf::from(r"\\host\share")],
        &SourcesFile::default(),
        &FolderReads::default(),
    );
    assert_eq!(rows[0].state, SourceState::Unreachable);
    assert_eq!(rows[0].message.as_deref(), Some(NETWORK));
}
