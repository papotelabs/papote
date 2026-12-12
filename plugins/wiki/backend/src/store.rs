//! A workspace's wiki: the index `<F>.json` and each doc's page, a Markdown file under `<F>/`, `F`
//! the Folder setting ([`Layout`]). "Doc" is the code's word for an entry; the person reads "page".
//! Files are written with `std::fs` (wiki: Wiki plugin › Storage); there is no in-process mutex
//! (the runner hands this component one message at a time), and the lock file guards the writes
//! against other writers. Reading is in [`crate::listing`], writing back in [`crate::write`].
//!
//! The departures, decided: a name another page has is refused ([`DocError::Taken`]); the limits
//! of a page and its sources are settings, checked when writing only; a rename's relinking can be
//! turned off (`rewriteLinks`); and a listing reads no page's text, only whether it has some.

use crate::doc::{Doc, DocDetails, DocId, InvalidDoc, Limits, Source, check_link_name, relink, same_name};
use crate::fsio::pages_on_disk;
use crate::layout::{Layout, same_page};
use crate::listing::{Listing, Texts};
use crate::lock::{self, Clock, LockError, WikiLock};

pub(crate) use crate::orphans::Orphan;

/// A doc, where its page is kept (`/`-separated, relative to the folder that holds the pages'
/// folder), and whether its page says anything.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct StoredDoc {
    pub(crate) doc: Doc,
    pub(crate) page: String,
    pub(crate) written: bool,
}

/// What an edit changes. A field left `None` keeps its value, so an edit of the name cannot wipe
/// the page.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct DocChange {
    pub(crate) name: Option<String>,
    pub(crate) description: Option<String>,
    pub(crate) dir: Option<String>,
    pub(crate) sources: Option<Vec<Source>>,
    pub(crate) documentation: Option<String>,
}

impl DocChange {
    /// `details` with each field this change names replaced.
    fn apply(self, details: &mut DocDetails) {
        let Self {
            name,
            description,
            dir,
            sources,
            documentation,
        } = self;
        details.name = name.unwrap_or(std::mem::take(&mut details.name));
        details.description = description.unwrap_or(std::mem::take(&mut details.description));
        details.dir = dir.unwrap_or(std::mem::take(&mut details.dir));
        details.sources = sources.unwrap_or(std::mem::take(&mut details.sources));
        details.documentation = documentation.unwrap_or(std::mem::take(&mut details.documentation));
    }
}

/// Why a change to the wiki was refused or failed.
#[derive(Debug, PartialEq)]
pub(crate) enum DocError {
    /// The details broke a rule of [`Doc`].
    Invalid(InvalidDoc),
    /// Another page already has this name (decided 5).
    Taken(String),
    /// No doc has this id.
    NotFound(DocId),
    /// The page named is not one no doc lists: the message says what it is instead.
    NotAnOrphan(String),
    /// Another writer held the lock for as long as a writer waits.
    Busy,
    /// This file (relative to the workspace) changed between the read and the write, by a writer
    /// that does not take the lock (an agent's `files.write`, an editor): the write stopped.
    Changed(String),
    /// The write would replace or move this page (relative to the workspace), which is not UTF-8.
    Unreadable(String),
    /// The wiki could not be read or written.
    Storage(String),
}

impl std::fmt::Display for DocError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Invalid(error) => write!(f, "{error}"),
            Self::Taken(name) => write!(f, "another page is already named {name:?}"),
            Self::NotFound(id) => write!(f, "no doc has id {id}"),
            Self::NotAnOrphan(message) | Self::Storage(message) => f.write_str(message),
            Self::Busy => f.write_str("another change to the wiki is in progress; try again"),
            Self::Changed(file) => write!(f, "{file} changed while the wiki was being written, so the change was not made; try again"),
            Self::Unreadable(page) => write!(
                f,
                "{page} is not UTF-8 text, so the wiki does not write over it or move it: save it as UTF-8 text, then try again"
            ),
        }
    }
}

impl From<LockError> for DocError {
    fn from(error: LockError) -> Self {
        match error {
            LockError::Busy => Self::Busy,
            LockError::Failed(message) => Self::Storage(message),
        }
    }
}

/// A new doc id: a UUID v4 (random, so two writers cannot mint the same one).
pub type Mint = Box<dyn FnMut() -> String>;

/// One wiki, with the settings it is written under.
pub(crate) struct Store {
    pub(crate) layout: Layout,
    /// `maxPageChars` and `maxSources`, checked when writing.
    pub(crate) limits: Limits,
    /// `rewriteLinks`: whether a rename carries the links to the page along.
    pub(crate) rewrite_links: bool,
    pub(crate) clock: Box<dyn Clock>,
    pub(crate) mint: Mint,
}

impl Store {
    /// The docs, in listing order, without their pages' text. Entries without an id or a page are
    /// given one, and the listing is written back with it, so both stay the same from one read to
    /// the next.
    pub(crate) fn list(&mut self) -> Result<Vec<StoredDoc>, DocError> {
        Ok(self.listing_with(Texts::Skip)?.docs)
    }

    /// The docs with their pages' text: for a search, or a doc on its own.
    pub(crate) fn list_texts(&mut self) -> Result<Vec<StoredDoc>, DocError> {
        Ok(self.listing_with(Texts::Read)?.docs)
    }

    /// The docs with their pages' text, read without the write lock, so that a read cannot be
    /// refused as busy while another writer holds it. `None` when the listing is to be written back
    /// first (an entry without an id or a page: what a read would mint is not kept): the next
    /// [`Self::list`] does it.
    pub(crate) fn peek_texts(&mut self) -> Result<Option<Vec<StoredDoc>>, DocError> {
        let listing = self.read_listing(Texts::Read).map_err(DocError::Storage)?;
        Ok((!listing.rewrite).then_some(listing.docs))
    }

    /// The listing without the pages' text and without the write lock, even when it is to be
    /// written back: [`Listing::minted`] says which ids are not kept yet.
    pub(crate) fn peek(&mut self) -> Result<Listing, DocError> {
        self.read_listing(Texts::Skip).map_err(DocError::Storage)
    }

    /// The listing, written back first when it is to be (and then read with the pages' text).
    pub(crate) fn listing_with(&mut self, texts: Texts) -> Result<Listing, DocError> {
        let listing = self.read_listing(texts).map_err(DocError::Storage)?;
        if !listing.rewrite {
            return Ok(listing);
        }
        // Read again under the lock: the files may have changed, and are to be written.
        let _writing = self.write_lock()?;
        let mut listing = self.read_listing(Texts::Read).map_err(DocError::Storage)?;
        if listing.rewrite {
            let docs = std::mem::take(&mut listing.docs);
            self.write_listing(&docs, &listing)?;
            listing.docs = docs;
            listing.minted.clear();
        }
        Ok(listing)
    }

    /// The doc `id`, with its page's text.
    pub(crate) fn get(&mut self, id: &DocId) -> Result<StoredDoc, DocError> {
        self.list_texts()?
            .into_iter()
            .find(|stored| stored.doc.id() == id)
            .ok_or_else(|| DocError::NotFound(id.clone()))
    }

    /// Adds a doc at the end of the listing, under a freshly minted id, with a page of its own.
    /// Makes the folder that holds the index when there is none.
    pub(crate) fn create(&mut self, details: DocDetails) -> Result<StoredDoc, DocError> {
        let doc = Doc::try_new(DocId::new((self.mint)()), details, self.limits).map_err(DocError::Invalid)?;
        check_link_name(doc.name()).map_err(DocError::Invalid)?;
        let state = self.layout.state();
        std::fs::create_dir_all(&state).map_err(|error| DocError::Storage(format!("failed to make {}: {error}", self.layout.shown(&state))))?;
        let layout = self.layout.clone();
        self.change(|docs| {
            refuse_taken(docs, doc.name(), None)?;
            // The files on disk too: one no entry lists (an orphan) is not written over.
            let on_disk = pages_on_disk(&layout).map_err(DocError::Storage)?;
            let taken: Vec<&str> = docs.iter().map(|other| other.page.as_str()).chain(on_disk.iter().map(String::as_str)).collect();
            let written = !doc.documentation().is_empty();
            let created = StoredDoc {
                page: layout.page_for(&doc, &taken),
                doc,
                written,
            };
            docs.push(created.clone());
            Ok(created)
        })
    }

    /// Changes what `change` names of a doc, keeping the rest, its id and its place. A new name
    /// carries the `[[Doc name]]` links to it along, in every doc (unless `rewriteLinks` is off);
    /// a new name or folder renames the page to match.
    pub(crate) fn update(&mut self, id: &DocId, change: DocChange) -> Result<StoredDoc, DocError> {
        let (layout, limits, rewrite_links) = (self.layout.clone(), self.limits, self.rewrite_links);
        self.change(|docs| apply_change(docs, id, change, &layout, limits, rewrite_links))
    }

    /// Removes a doc from the listing, and its page with it.
    pub(crate) fn delete(&mut self, id: &DocId) -> Result<(), DocError> {
        self.change(|docs| {
            let index = docs
                .iter()
                .position(|existing| existing.doc.id() == id)
                .ok_or_else(|| DocError::NotFound(id.clone()))?;
            docs.remove(index);
            Ok(())
        })
    }

    /// This store's turn at the lock file, under a token of its own.
    pub(crate) fn write_lock(&mut self) -> Result<WikiLock, DocError> {
        let token = (self.mint)();
        Ok(lock::take(&self.layout.lock_file(), self.clock.as_mut(), &token)?)
    }

    /// Reads the listing with every page's text, lets `edit` change it, and writes it back.
    pub(crate) fn change<T>(&mut self, edit: impl FnOnce(&mut Vec<StoredDoc>) -> Result<T, DocError>) -> Result<T, DocError> {
        if !self.layout.state().exists() {
            // No folder for the index, so no listing: only a create, which makes it first, writes.
            return edit(&mut Vec::new());
        }
        let _writing = self.write_lock()?;
        let mut listing = self.read_listing(Texts::Read).map_err(DocError::Storage)?;
        let mut docs = std::mem::take(&mut listing.docs);
        let edited = edit(&mut docs)?;
        self.write_listing(&docs, &listing)?;
        Ok(edited)
    }
}

/// Refuses `name` when a doc of `docs` other than `except` has it.
pub(crate) fn refuse_taken(docs: &[StoredDoc], name: &str, except: Option<&DocId>) -> Result<(), DocError> {
    match docs.iter().find(|other| Some(other.doc.id()) != except && same_name(other.doc.name(), name)) {
        Some(other) => Err(DocError::Taken(other.doc.name().to_owned())),
        None => Ok(()),
    }
}

/// Applies `change` to the doc `id` of `docs`: renaming or moving it gives it a new page, and a
/// rename carries the links to it along.
fn apply_change(docs: &mut [StoredDoc], id: &DocId, change: DocChange, layout: &Layout, limits: Limits, rewrite_links: bool) -> Result<StoredDoc, DocError> {
    let index = docs
        .iter()
        .position(|existing| existing.doc.id() == id)
        .ok_or_else(|| DocError::NotFound(id.clone()))?;
    let slot = &docs[index].doc;
    let mut details = slot.details();
    change.apply(&mut details);
    let doc = Doc::try_new(id.clone(), details, limits.allowing(slot)).map_err(DocError::Invalid)?;
    if slot.name() != doc.name() {
        check_link_name(doc.name()).map_err(DocError::Invalid)?;
    }
    if !same_name(slot.name(), doc.name()) {
        refuse_taken(docs, doc.name(), Some(id))?;
    }
    let renamed_from = (slot.name() != doc.name()).then(|| slot.name().to_owned());
    if slot.name() != doc.name() || slot.dir() != doc.dir() {
        // The files on disk too, bar this doc's own page (it is moved): an orphan is not written over.
        let on_disk = pages_on_disk(layout).map_err(DocError::Storage)?;
        let own = docs[index].page.as_str();
        let others = docs
            .iter()
            .enumerate()
            .filter(|(other, _)| *other != index)
            .map(|(_, other)| other.page.as_str());
        let taken: Vec<&str> = others.chain(on_disk.iter().map(String::as_str).filter(|page| !same_page(page, own))).collect();
        docs[index].page = layout.page_for(&doc, &taken);
    }
    docs[index].written = !doc.documentation().is_empty();
    docs[index].doc = doc;
    // In the same write as the rename: a link to the old name would lead nowhere.
    if let Some(old_name) = renamed_from.filter(|_| rewrite_links) {
        let new_name = docs[index].doc.name().to_owned();
        for each in docs.iter_mut() {
            each.doc = relinked(&each.doc, &old_name, &new_name, limits)?;
        }
    }
    Ok(docs[index].clone())
}

/// `doc` with its `[[old_name]]` links leading to `new_name` instead. Checked again, as any edit
/// is: a longer name can take a page past its limit, and that refuses the rename.
fn relinked(doc: &Doc, old_name: &str, new_name: &str, limits: Limits) -> Result<Doc, DocError> {
    let documentation = relink(doc.documentation(), old_name, new_name);
    if documentation == doc.documentation() {
        return Ok(doc.clone());
    }
    Doc::try_new(
        doc.id().clone(),
        DocDetails {
            documentation,
            ..doc.details()
        },
        limits.allowing(doc),
    )
    .map_err(DocError::Invalid)
}
