//! Unlisted pages (the code says *orphan*): a `.md` file under the pages' folder, at any depth,
//! that no entry lists. The tab lists docs, so it would never show; it is listed apart instead, for
//! the person to add to the wiki or delete. Never either by itself: an agent may be writing it
//! mid-turn, or have left it there on purpose (wiki: Wiki plugin › Unlisted pages).

use crate::doc::{Doc, DocDetails, DocId, check_link_name};
use crate::fsio::{pages_on_disk, read_bytes, read_page_text, remove_empty_folders};
use crate::layout::{same_page, title_of};
use crate::listing::Texts;
use crate::store::{DocError, Store, StoredDoc, refuse_taken};

/// A page no doc lists.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Orphan {
    /// Where the page is, relative to the folder that holds the pages' folder, as a doc's is.
    pub(crate) page: String,
    /// The page's first `# ` heading; its file name when it has none.
    pub(crate) title: String,
}

/// What a listing shows, from one read of the index: the docs, what is wrong with the entries it
/// skipped, and the unlisted pages.
#[derive(Debug)]
pub(crate) struct Overview {
    pub(crate) docs: Vec<StoredDoc>,
    pub(crate) problems: Vec<String>,
    pub(crate) orphans: Vec<Orphan>,
}

impl Store {
    /// The docs without their pages' text (an entry that is no doc, such as a page outside the
    /// wiki's folder or a bad url, is left out and named in `problems`, not a reason to refuse the
    /// listing), and the pages none of them names, in path order.
    ///
    /// A page that a skipped (invalid) entry of the index still names is not unlisted: the entry is kept.
    pub(crate) fn overview(&mut self) -> Result<Overview, DocError> {
        let listing = self.listing_with(Texts::Skip)?;
        let kept = listing.skipped_pages(&self.layout);
        let layout = &self.layout;
        let mut orphans = Vec::new();
        for page in pages_on_disk(layout).map_err(DocError::Storage)? {
            if listing.docs.iter().any(|stored| same_page(&stored.page, &page)) || kept.iter().any(|kept| same_page(kept, &page)) {
                continue;
            }
            // Read for its title only: a page that is not text still shows, by its file name.
            let text = read_page_text(layout, &layout.page_file(&page)).ok().flatten().unwrap_or_default();
            orphans.push(Orphan {
                title: title_of(&text, &page),
                page,
            });
        }
        Ok(Overview {
            docs: listing.docs,
            problems: listing.problems,
            orphans,
        })
    }

    /// Adds the orphan `page` to the wiki as it is, where it is: named for its title, filed in its
    /// folder. A title another page has is refused, as any name is.
    pub(crate) fn adopt(&mut self, page: &str) -> Result<StoredDoc, DocError> {
        let page = self.orphan_path(page)?;
        let path = self.layout.page_file(&page);
        let text = match read_bytes(&self.layout, &path).map_err(DocError::Storage)? {
            Some(bytes) => String::from_utf8(bytes).map_err(|_| DocError::NotAnOrphan(format!("{page} is not UTF-8 text, which a page is")))?,
            None => return Err(DocError::NotAnOrphan(format!("there is no page {page}"))),
        };
        let id = DocId::new((self.mint)());
        let limits = self.limits;
        let _writing = self.write_lock()?;
        let mut listing = self.read_listing(Texts::Read).map_err(DocError::Storage)?;
        refuse_listed(&listing.docs, &page)?;
        refuse_kept(&listing.skipped_pages(&self.layout), &page)?;
        let segments: Vec<&str> = page.split('/').collect();
        // A heading a link cannot name (`# C# notes`) gives way to the file's name.
        let title = Some(title_of(&text, &page))
            .filter(|title| check_link_name(title).is_ok())
            .unwrap_or_else(|| title_of("", &page));
        let details = DocDetails {
            name: title,
            description: String::new(),
            // Between the pages' folder and the file name.
            dir: segments[1..segments.len() - 1].join("/"),
            sources: Vec::new(),
            documentation: text,
        };
        let doc = Doc::try_new(id, details, limits).map_err(DocError::Invalid)?;
        check_link_name(doc.name()).map_err(DocError::Invalid)?;
        let mut docs = std::mem::take(&mut listing.docs);
        refuse_taken(&docs, doc.name(), None)?;
        // The file stays as it is: written as the page's own text, it is not written again.
        listing.pages.insert(page.clone(), doc.documentation().to_owned());
        let written = !doc.documentation().is_empty();
        let adopted = StoredDoc { doc, page, written };
        docs.push(adopted.clone());
        self.write_listing(&docs, &listing)?;
        Ok(adopted)
    }

    /// Deletes the orphan `page`, and the folders it leaves empty.
    pub(crate) fn delete_orphan(&mut self, page: &str) -> Result<(), DocError> {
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

    /// `raw` checked as a page's path, for naming an orphan.
    fn orphan_path(&self, raw: &str) -> Result<String, DocError> {
        self.layout.page_path(raw).map_err(DocError::NotAnOrphan)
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
