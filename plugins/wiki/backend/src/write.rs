//! Writing the wiki back (wiki: Wiki plugin › Safe writes): the pages that changed, then the
//! index, then the removal of pages no entry lists any more. The lock keeps out the other copies
//! of the plugin, but not an agent writing a page with `files.write`, nor a person's editor: so
//! every file this write replaces or removes is checked to be as the read saw it (its bytes'
//! fingerprint, or still absent), all of them before the first write and each again just before
//! its own. A file changed meanwhile stops the write ([`DocError::Changed`]) rather than lose that
//! change. A page that is not UTF-8 text is never written over or moved ([`DocError::Unreadable`]).

use serde::Serialize;

use crate::fsio::{read_bytes, remove_page, replace_file};
use crate::layout::{Layout, same_page};
use crate::listing::{IndexEntry, Listing, fingerprint};
use crate::store::{DocError, Store, StoredDoc};

/// The index as written: the docs in field order, then the entries skipped, as they were.
#[derive(Serialize)]
struct IndexOut<'a> {
    docs: Vec<EntryOut<'a>>,
}

#[derive(Serialize)]
#[serde(untagged)]
enum EntryOut<'a> {
    Doc(IndexEntry),
    Skipped(&'a serde_json::Value),
}

impl Store {
    /// Writes `docs` over what `read` found: the pages that changed, then the index, then the
    /// removal of pages no doc lists any more. The skipped entries follow the docs as they were.
    pub(crate) fn write_listing(&self, docs: &[StoredDoc], read: &Listing) -> Result<(), DocError> {
        let layout = &self.layout;
        refuse_unreadable(layout, docs, read)?;
        let pages: Vec<(&StoredDoc, String)> = docs
            .iter()
            .filter_map(|stored| {
                let documentation = stored.doc.documentation();
                let unchanged = read.pages.get(&stored.page).map(String::as_str) == Some(documentation);
                let contents = if documentation.is_empty() {
                    String::new()
                } else {
                    format!("{documentation}\n")
                };
                (!unchanged).then_some((stored, contents))
            })
            .collect();
        // The page of a doc deleted, renamed or moved: the index no longer lists it.
        let gone: Vec<&String> = read
            .pages
            .keys()
            .filter(|page| !docs.iter().any(|stored| same_page(&stored.page, page)))
            .collect();
        // Before anything is written: a change made meanwhile stops the write whole.
        for (stored, _) in &pages {
            self.page_as_read(&stored.page, read)?;
        }
        self.index_as_read(read)?;
        for page in &gone {
            self.page_as_read(page, read)?;
        }
        // Pages before the index: a crash in between leaves an index whose pages are all there.
        for (stored, contents) in &pages {
            self.page_as_read(&stored.page, read)?;
            replace_file(layout, &layout.page_file(&stored.page), contents.as_bytes()).map_err(DocError::Storage)?;
        }
        let file = layout.index_file();
        let entries = docs
            .iter()
            .map(|stored| EntryOut::Doc(IndexEntry::from(stored)))
            .chain(read.skipped.iter().map(EntryOut::Skipped))
            .collect();
        let mut json = serde_json::to_vec_pretty(&IndexOut { docs: entries })
            .map_err(|error| DocError::Storage(format!("failed to encode {}: {error}", layout.shown(&file))))?;
        // Like the index files in this repository: a final newline, so a no-op update changes no byte.
        json.push(b'\n');
        self.index_as_read(read)?;
        replace_file(layout, &file, &json).map_err(DocError::Storage)?;
        for page in gone {
            match self.page_as_read(page, read) {
                Ok(()) => remove_page(layout, page),
                // The index is written: the file, changed since, stays as an unlisted page.
                Err(error) => eprintln!("wiki: {error}; it is kept as an unlisted page"),
            }
        }
        Ok(())
    }

    /// Refuses when the page `page` is not as `read` saw it: changed, made or removed since.
    fn page_as_read(&self, page: &str, read: &Listing) -> Result<(), DocError> {
        let file = self.layout.page_file(page);
        self.as_read(&file, read.seen.page(page))
    }

    /// Refuses when the index is not as `read` saw it.
    fn index_as_read(&self, read: &Listing) -> Result<(), DocError> {
        self.as_read(&self.layout.index_file(), read.seen.index)
    }

    fn as_read(&self, file: &std::path::Path, seen: Option<u64>) -> Result<(), DocError> {
        let now = read_bytes(&self.layout, file).map_err(DocError::Storage)?;
        if now.as_deref().map(fingerprint) == seen {
            return Ok(());
        }
        Err(DocError::Changed(self.layout.shown(file)))
    }
}

/// Refuses a write that would replace or move the page of a doc that is not UTF-8 text: what was
/// read of it is not what the file holds. Deleting the doc, or leaving it as it is, is fine.
fn refuse_unreadable(layout: &Layout, docs: &[StoredDoc], read: &Listing) -> Result<(), DocError> {
    for (id, page) in &read.unreadable {
        let Some(stored) = docs.iter().find(|stored| stored.doc.id() == id) else {
            continue;
        };
        let moved = !same_page(&stored.page, page);
        let rewritten = read.pages.get(page).map(String::as_str) != Some(stored.doc.documentation());
        if moved || rewritten {
            return Err(DocError::Unreadable(layout.in_workspace(page)));
        }
    }
    Ok(())
}
