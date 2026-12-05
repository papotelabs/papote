//! Unlisted pages (the code says *orphan*): a `.md` file under the pages' folder, at any depth,
//! that no entry lists. The tab lists docs, so it would never show; it is listed apart instead, for
//! the person to add to the wiki or delete. Never either by itself: an agent may be writing it
//! mid-turn, or have left it there on purpose (wiki: Wiki plugin › Unlisted pages).

use crate::doc::{Doc, DocDetails, DocId};
use crate::fsio::{pages_on_disk, read_bytes, read_page_text, remove_empty_folders};
use crate::layout::{Layout, same_page, title_of};
use crate::store::{DocError, Listing, Store, StoredDoc, Texts, refuse_taken};

/// A page no doc lists.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Orphan {
    /// Where the page is, relative to the folder that holds the pages' folder, as a doc's is.
    pub page: String,
    /// The page's first `# ` heading; its file name when it has none.
    pub title: String,
}

impl Store {
    /// The pages none of `listed` names, in path order.
    ///
    /// A page that a skipped (invalid) entry of the index still names is not one: the entry is kept.
    pub fn orphans(&mut self, listed: &[StoredDoc]) -> Result<Vec<Orphan>, DocError> {
        let kept = self.skipped_pages()?;
        let layout = &self.layout;
        let mut orphans = Vec::new();
        for page in pages_on_disk(layout).map_err(DocError::Storage)? {
            if listed.iter().any(|stored| same_page(&stored.page, &page)) || kept.iter().any(|kept| same_page(kept, &page)) {
                continue;
            }
            // Read for its title only: a page that is not text still shows, by its file name.
            let text = read_page_text(layout, &layout.page_file(&page)).ok().flatten().unwrap_or_default();
            orphans.push(Orphan {
                title: title_of(&text, &page),
                page,
            });
        }
        Ok(orphans)
    }

    /// Adds the orphan `page` to the wiki as it is, where it is: named for its title, filed in its
    /// folder. A title another page has is refused, as any name is.
    pub fn adopt(&mut self, page: &str) -> Result<StoredDoc, DocError> {
        let page = self.orphan_path(page)?;
        let path = self.layout.page_file(&page);
        let text = match read_bytes(&self.layout, &path).map_err(DocError::Storage)? {
            Some(bytes) => String::from_utf8(bytes).map_err(|_| DocError::NotAnOrphan(format!("{page} is not UTF-8 text, which a page is")))?,
            None => return Err(DocError::NotAnOrphan(format!("there is no page {page}"))),
        };
        let id = DocId::new((self.mint)());
        let limits = self.limits;
        let _writing = self.write_lock()?;
        let listing = self.read_listing(Texts::Read).map_err(DocError::Storage)?;
        refuse_listed(&listing.docs, &page)?;
        refuse_kept(&listing.skipped_pages(&self.layout), &page)?;
        let Listing {
            mut docs, mut pages, skipped, ..
        } = listing;
        let segments: Vec<&str> = page.split('/').collect();
        let details = DocDetails {
            name: title_of(&text, &page),
            description: String::new(),
            // Between the pages' folder and the file name.
            dir: segments[1..segments.len() - 1].join("/"),
            sources: Vec::new(),
            documentation: text,
        };
        let doc = Doc::try_new(id, details, limits).map_err(DocError::Invalid)?;
        refuse_taken(&docs, doc.name(), None)?;
        // The file stays as it is: written as the page's own text, it is not written again.
        pages.insert(page.clone(), doc.documentation().to_owned());
        let written = !doc.documentation().is_empty();
        let adopted = StoredDoc { doc, page, written };
        docs.push(adopted.clone());
        self.write_listing(&docs, &skipped, &pages).map_err(DocError::Storage)?;
        Ok(adopted)
    }

    /// Deletes the orphan `page`, and the folders it leaves empty.
    pub fn delete_orphan(&mut self, page: &str) -> Result<(), DocError> {
        let page = self.orphan_path(page)?;
        if !self.layout.state().exists() {
            return Err(DocError::NotAnOrphan(format!("there is no page {page}")));
        }
        let _writing = self.write_lock()?;
        let listing = self.read_listing(Texts::Skip).map_err(DocError::Storage)?;
        refuse_listed(&listing.docs, &page)?;
        refuse_kept(&listing.skipped_pages(&self.layout), &page)?;
        let path = self.layout.page_file(&page);
        match std::fs::remove_file(&path) {
            Ok(()) => {}
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Err(DocError::NotAnOrphan(format!("there is no page {page}"))),
            Err(error) => return Err(DocError::Storage(format!("failed to delete {}: {error}", self.layout.shown(&path)))),
        }
        remove_empty_folders(&self.layout, &path);
        Ok(())
    }

    /// The pages the skipped entries of the index name, as far as they are readable.
    fn skipped_pages(&mut self) -> Result<Vec<String>, DocError> {
        let listing = self.read_listing(Texts::Skip).map_err(DocError::Storage)?;
        Ok(listing.skipped_pages(&self.layout))
    }

    /// `raw` checked as a page's path, for naming an orphan.
    fn orphan_path(&self, raw: &str) -> Result<String, DocError> {
        self.layout.page_path(raw).map_err(DocError::NotAnOrphan)
    }
}

impl Listing {
    /// The pages the skipped entries name, checked as paths; an entry with no readable page names none.
    fn skipped_pages(&self, layout: &Layout) -> Vec<String> {
        let named = self.skipped.iter().filter_map(|raw| raw["page"].as_str());
        named.filter_map(|raw| layout.page_path(raw).ok()).collect()
    }
}

/// Refuses `page` when a skipped entry of the index names it: the entry is kept, so the page is not an orphan.
fn refuse_kept(kept: &[String], page: &str) -> Result<(), DocError> {
    if kept.iter().any(|kept| same_page(kept, page)) {
        return Err(DocError::NotAnOrphan(format!(
            "{page} is the page of an index entry that is skipped as invalid, but kept"
        )));
    }
    Ok(())
}

/// Refuses `page` when one of `docs` names it: it is that doc's, not an orphan.
fn refuse_listed(docs: &[StoredDoc], page: &str) -> Result<(), DocError> {
    match docs.iter().find(|stored| same_page(&stored.page, page)) {
        Some(stored) => Err(DocError::NotAnOrphan(format!("{page} is the page of the doc {:?}", stored.doc.name()))),
        None => Ok(()),
    }
}
