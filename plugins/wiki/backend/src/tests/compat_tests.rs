//! The compatibility test (wiki: Wiki plugin › Tests): this repository's own wiki, `.papote/wiki.json`
//! and `.papote/wiki/`, written by the Wiki plugin, read with Folder set to `.papote/wiki`. The original
//! is only read; every write goes to a copy in a temp folder, which must come out byte for byte
//! as it went in.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::Instant;

use super::{Overviews as _, TempDir, store_in};
use crate::listing::Texts;
use crate::store::DocChange;

const FOLDER: &str = ".papote/wiki";

fn repository() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join("..").join("..")
}

/// Whether this checkout holds the wiki: a public clone does not (the wiki is kept out of the
/// repository), and then the two tests below have nothing to read and say so.
fn wiki_present() -> bool {
    let present = repository().join(".papote").join("wiki.json").is_file();
    if !present {
        eprintln!("skipped: this checkout has no .papote/wiki.json, the wiki these tests read");
    }
    present
}

/// Every file under `dir`, by its path relative to `dir`, with its bytes.
fn files_under(dir: &Path) -> BTreeMap<String, Vec<u8>> {
    let mut files = BTreeMap::new();
    let mut folders = vec![dir.to_path_buf()];
    while let Some(folder) = folders.pop() {
        for entry in std::fs::read_dir(&folder).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                folders.push(path);
            } else {
                let relative = path.strip_prefix(dir).unwrap().to_string_lossy().replace('\\', "/");
                files.insert(relative, std::fs::read(&path).unwrap());
            }
        }
    }
    files
}

/// The wiki's files: the index and the pages.
fn wiki_files(root: &Path) -> BTreeMap<String, Vec<u8>> {
    let mut files: BTreeMap<String, Vec<u8>> = files_under(&root.join(".papote").join("wiki"))
        .into_iter()
        .map(|(path, bytes)| (format!("wiki/{path}"), bytes))
        .collect();
    files.insert("wiki.json".to_owned(), std::fs::read(root.join(".papote").join("wiki.json")).unwrap());
    files
}

fn copy_of_the_wiki(to: &Path) {
    for (path, bytes) in wiki_files(&repository()) {
        let target = path.split('/').fold(to.join(".papote"), |path, segment| path.join(segment));
        std::fs::create_dir_all(target.parent().unwrap()).unwrap();
        std::fs::write(target, bytes).unwrap();
    }
}

/// The bytes without one final newline: the plugin ends `wiki.json` with one, and the index
/// the Papote wiki was written with (by hand or by a tool that did not) has none.
fn without_final_newline(bytes: &[u8]) -> &[u8] {
    bytes
        .strip_suffix(
            b"
",
        )
        .unwrap_or(bytes)
}

#[test]
fn this_repositorys_wiki_reads_without_a_rewrite() {
    if !wiki_present() {
        return;
    }
    let mut store = store_in(&repository(), FOLDER);

    // `read_listing` never writes; `rewrite` says whether `list` would.
    let listing = store.read_listing(Texts::Read).expect("the repository's wiki reads");

    assert!(listing.docs.len() >= 40, "{} pages", listing.docs.len());
    assert!(!listing.rewrite, "every entry has its id and page");
    // A page the repository keeps (its wiki is a part of the workspace's own).
    assert!(listing.docs.iter().any(|stored| stored.doc.name() == "Overview"));
}

#[test]
fn this_repositorys_wiki_loads_lists_and_survives_a_no_op_update_byte_for_byte() {
    if !wiki_present() {
        return;
    }
    let dir = TempDir::new();
    copy_of_the_wiki(dir.path());
    let before = wiki_files(dir.path());
    let mut store = store_in(dir.path(), FOLDER);

    let started = Instant::now();
    let listed = store.list().expect("lists");
    let without_texts = started.elapsed();
    let started = Instant::now();
    let with_texts = store.list_texts().expect("lists with texts");
    let reading_texts = started.elapsed();
    let orphans = store.orphans().expect("unlisted pages");
    eprintln!(
        "wiki compat: {} pages, {} unlisted; a listing took {without_texts:?} without the texts, {reading_texts:?} with them",
        listed.len(),
        orphans.len()
    );

    assert_eq!(listed.len(), with_texts.len());
    for (summary, full) in listed.iter().zip(&with_texts) {
        assert_eq!(summary.written, !full.doc.documentation().is_empty(), "{}", full.doc.name());
        assert_eq!(summary.page, full.page);
    }
    let first = with_texts[0].doc.id().clone();
    let last = with_texts[with_texts.len() - 1].doc.id().clone();
    store.update(&first, DocChange::default()).expect("a no-op update");
    store.update(&last, DocChange::default()).expect("a no-op update");

    let after = wiki_files(dir.path());
    assert_eq!(before.keys().collect::<Vec<_>>(), after.keys().collect::<Vec<_>>(), "no file added or removed");
    for (path, bytes) in &before {
        assert!(without_final_newline(&after[path]) == without_final_newline(bytes), "{path} changed");
    }
}
