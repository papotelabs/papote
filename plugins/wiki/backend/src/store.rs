//! A workspace's wiki: the index `<F>.json` and each doc's page, a Markdown file under `<F>/`, `F`
//! the Folder setting ([`Layout`]). "Doc" is the code's word for an entry; the person reads "page".
//! Files are written with `std::fs` (wiki: Wiki plugin › Storage); there is no in-process mutex
//! (the runner hands this component one message at a time), and the lock file guards the writes
//! against other writers.
//!
//! The departures, decided: a name another page has is refused ([`DocError::Taken`]); the limits
//! of a page and its sources are settings, checked when writing only; a rename's relinking can be
//! turned off (`rewriteLinks`); and a listing reads no page's text, only whether it has some.

use std::collections::HashMap;

use serde::{Deserialize, Serialize};

use crate::doc::{Doc, DocDetails, DocId, InvalidDoc, Limits, Source, relink, same_name};
use crate::fsio::{has_text, pages_on_disk, read_bytes, read_page_text, remove_page, replace_file};
use crate::layout::{Layout, same_page};
use crate::lock::{self, Clock, LockError, WikiLock};

pub use crate::orphans::Orphan;

/// A doc as the index lists it. Folder, sources and page default to empty, so an older listing
/// still reads. So does an entry without an id or a page (one an agent added, told to leave both
/// out), which gets them the next time it is read.
#[derive(Debug, Serialize, Deserialize)]
struct IndexEntry {
    #[serde(default)]
    id: String,
    name: String,
    #[serde(default)]
    description: String,
    #[serde(default)]
    dir: String,
    #[serde(default)]
    sources: Vec<Source>,
    /// What sources were called when they were only files: read as file sources, put before
    /// `sources`, never written.
    #[serde(default, skip_serializing)]
    files: Option<Vec<String>>,
    /// Where the page is, relative to the folder that holds the pages' folder: `wiki/tabs/git.md`.
    #[serde(default)]
    page: String,
    /// The page itself, where old listings kept it: read, moved to the page, never written.
    #[serde(default, skip_serializing)]
    documentation: Option<String>,
}

impl From<&StoredDoc> for IndexEntry {
    fn from(stored: &StoredDoc) -> Self {
        let doc = &stored.doc;
        Self {
            id: doc.id().to_string(),
            name: doc.name().to_owned(),
            description: doc.description().to_owned(),
            dir: doc.dir().to_owned(),
            sources: doc.sources().to_vec(),
            files: None,
            page: stored.page.clone(),
            documentation: None,
        }
    }
}

/// The index's top level: an object, so a field can be added beside the list without a migration.
/// The entries are kept as JSON until read one by one, so that one that is not a doc (it is read
/// as [`IndexEntry`], then checked as a [`Doc`]) is skipped, and written back as it was.
#[derive(Debug, Default, Deserialize)]
struct Index {
    docs: Vec<serde_json::Value>,
}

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

/// A doc, where its page is kept (`/`-separated, relative to the folder that holds the pages'
/// folder), and whether its page says anything.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoredDoc {
    pub doc: Doc,
    pub page: String,
    pub written: bool,
}

/// What an edit changes. A field left `None` keeps its value, so an edit of the name cannot wipe
/// the page.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DocChange {
    pub name: Option<String>,
    pub description: Option<String>,
    pub dir: Option<String>,
    pub sources: Option<Vec<Source>>,
    pub documentation: Option<String>,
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
pub enum DocError {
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
pub struct Store {
    pub layout: Layout,
    /// `maxPageChars` and `maxSources`, checked when writing.
    pub limits: Limits,
    /// `rewriteLinks`: whether a rename carries the links to the page along.
    pub rewrite_links: bool,
    pub clock: Box<dyn Clock>,
    pub mint: Mint,
}

/// A listing as read from disk.
#[derive(Debug, Default)]
pub(crate) struct Listing {
    pub(crate) docs: Vec<StoredDoc>,
    /// What each page that is on disk held, trimmed: a page is written only when its doc says
    /// something else, and one no doc lists any more is removed. Empty when texts were not read.
    pub(crate) pages: HashMap<String, String>,
    /// Whether the listing is to be written back: an entry got an id or a page, or a page was
    /// moved out of the index.
    pub(crate) rewrite: bool,
    /// The entries that are no doc, as the index has them (written back untouched, for the person
    /// to fix), and what is wrong with each: hand-written entries must not hide the others.
    pub(crate) skipped: Vec<serde_json::Value>,
    pub(crate) problems: Vec<String>,
}

/// What reading one index entry gave.
enum Entry {
    Doc(StoredDoc),
    /// Not a doc: why.
    Skipped(String),
}

/// `page` when no earlier doc keeps it: two entries naming one page would write over each other, so
/// the later one gets its own (an empty page, set when it is written).
fn unshared_page(page: Option<String>, earlier: &[StoredDoc], rewrite: &mut bool) -> String {
    match page {
        Some(page) if !earlier.iter().any(|other| same_page(&other.page, &page)) => page,
        _ => {
            *rewrite = true;
            String::new()
        }
    }
}

/// Whether a read takes each page's text, or only whether it has some (a listing).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Texts {
    Read,
    Skip,
}

impl Store {
    /// The docs, in listing order, without their pages' text. Entries without an id or a page are
    /// given one, and the listing is written back with it, so both stay the same from one read to
    /// the next.
    pub fn list(&mut self) -> Result<Vec<StoredDoc>, DocError> {
        self.list_with(Texts::Skip)
    }

    /// The docs with their pages' text: for a search, or a doc on its own.
    pub fn list_texts(&mut self) -> Result<Vec<StoredDoc>, DocError> {
        self.list_with(Texts::Read)
    }

    /// [`Self::list`], and what is wrong with the entries it skipped: an entry that is no doc (a
    /// page outside the wiki's folder, a bad url) is left out, not a reason to refuse the listing.
    pub fn list_checked(&mut self) -> Result<(Vec<StoredDoc>, Vec<String>), DocError> {
        let listing = self.listing_with(Texts::Skip)?;
        Ok((listing.docs, listing.problems))
    }

    /// The docs with their pages' text, read without the write lock, so that a read cannot be
    /// refused as busy while another writer holds it. `None` when the listing is to be written back
    /// first (an entry without an id or a page: what a read would mint is not kept): the next
    /// [`Self::list`] does it.
    pub fn peek_texts(&mut self) -> Result<Option<Vec<StoredDoc>>, DocError> {
        let listing = self.read_listing(Texts::Read).map_err(DocError::Storage)?;
        Ok((!listing.rewrite).then_some(listing.docs))
    }

    fn list_with(&mut self, texts: Texts) -> Result<Vec<StoredDoc>, DocError> {
        Ok(self.listing_with(texts)?.docs)
    }

    fn listing_with(&mut self, texts: Texts) -> Result<Listing, DocError> {
        let listing = self.read_listing(texts).map_err(DocError::Storage)?;
        if !listing.rewrite {
            return Ok(listing);
        }
        // Read again under the lock: the files may have changed, and are to be written.
        let _writing = self.write_lock()?;
        let listing = self.read_listing(Texts::Read).map_err(DocError::Storage)?;
        if listing.rewrite {
            self.write_listing(&listing.docs, &listing.skipped, &listing.pages).map_err(DocError::Storage)?;
        }
        Ok(listing)
    }

    /// The doc `id`, with its page's text.
    pub fn get(&mut self, id: &DocId) -> Result<StoredDoc, DocError> {
        self.list_texts()?
            .into_iter()
            .find(|stored| stored.doc.id() == id)
            .ok_or_else(|| DocError::NotFound(id.clone()))
    }

    /// Adds a doc at the end of the listing, under a freshly minted id, with a page of its own.
    /// Makes the folder that holds the index when there is none.
    pub fn create(&mut self, details: DocDetails) -> Result<StoredDoc, DocError> {
        let doc = Doc::try_new(DocId::new((self.mint)()), details, self.limits).map_err(DocError::Invalid)?;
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
    pub fn update(&mut self, id: &DocId, change: DocChange) -> Result<StoredDoc, DocError> {
        let (layout, limits, rewrite_links) = (self.layout.clone(), self.limits, self.rewrite_links);
        self.change(|docs| apply_change(docs, id, change, &layout, limits, rewrite_links))
    }

    /// Removes a doc from the listing, and its page with it.
    pub fn delete(&mut self, id: &DocId) -> Result<(), DocError> {
        self.change(|docs| {
            let index = docs
                .iter()
                .position(|existing| existing.doc.id() == id)
                .ok_or_else(|| DocError::NotFound(id.clone()))?;
            docs.remove(index);
            Ok(())
        })
    }

    /// This store's turn at the lock file.
    pub(crate) fn write_lock(&mut self) -> Result<WikiLock, DocError> {
        Ok(lock::take(&self.layout.lock_file(), self.clock.as_mut())?)
    }

    /// Reads the listing with every page's text, lets `edit` change it, and writes it back.
    pub(crate) fn change<T>(&mut self, edit: impl FnOnce(&mut Vec<StoredDoc>) -> Result<T, DocError>) -> Result<T, DocError> {
        if !self.layout.state().exists() {
            // No folder for the index, so no listing: only a create, which makes it first, writes.
            return edit(&mut Vec::new());
        }
        let _writing = self.write_lock()?;
        let Listing { mut docs, pages, skipped, .. } = self.read_listing(Texts::Read).map_err(DocError::Storage)?;
        let edited = edit(&mut docs)?;
        self.write_listing(&docs, &skipped, &pages).map_err(DocError::Storage)?;
        Ok(edited)
    }

    /// Writes a listing whose pages held `before`: the pages that changed, then the index, then
    /// the removal of pages no doc lists any more. The `skipped` entries follow the docs as they were.
    pub(crate) fn write_listing(&self, docs: &[StoredDoc], skipped: &[serde_json::Value], before: &HashMap<String, String>) -> Result<(), String> {
        let layout = &self.layout;
        // Pages before the index: a crash in between leaves an index whose pages are all there.
        for stored in docs {
            let documentation = stored.doc.documentation();
            if before.get(&stored.page).map(String::as_str) != Some(documentation) {
                let contents = if documentation.is_empty() {
                    String::new()
                } else {
                    format!("{documentation}\n")
                };
                replace_file(layout, &layout.page_file(&stored.page), contents.as_bytes())?;
            }
        }
        let file = layout.index_file();
        let entries = docs
            .iter()
            .map(|stored| EntryOut::Doc(IndexEntry::from(stored)))
            .chain(skipped.iter().map(EntryOut::Skipped))
            .collect();
        let index = IndexOut { docs: entries };
        let mut json = serde_json::to_vec_pretty(&index).map_err(|error| format!("failed to encode {}: {error}", layout.shown(&file)))?;
        // Like the index files in this repository: a final newline, so a no-op update changes no byte.
        json.push(b'\n');
        replace_file(layout, &file, &json)?;
        // The page of a doc deleted, renamed or moved: the index no longer lists it.
        for page in before.keys() {
            if !docs.iter().any(|stored| same_page(&stored.page, page)) {
                remove_page(layout, page);
            }
        }
        Ok(())
    }

    /// Reads the listing. No index means no docs yet; a page the index names that is not there is
    /// an empty one.
    pub(crate) fn read_listing(&mut self, texts: Texts) -> Result<Listing, String> {
        let file = self.layout.index_file();
        let Some(bytes) = read_bytes(&self.layout, &file)? else {
            return Ok(Listing::default());
        };
        let index: Index = serde_json::from_slice(&bytes).map_err(|error| format!("{} is not a valid doc index: {error}", self.layout.shown(&file)))?;
        let mut listing = Listing::default();
        let shown = self.layout.shown(&file);
        for (position, raw) in index.docs.into_iter().enumerate() {
            let name = raw["name"].as_str().map_or_else(|| format!("#{}", position + 1), |name| format!("{name:?}"));
            let entry = match serde_json::from_value::<IndexEntry>(raw.clone()) {
                Ok(entry) => self.read_entry(entry, &listing.docs, &mut listing.pages, &mut listing.rewrite, texts)?,
                Err(error) => Entry::Skipped(format!("is not a doc entry: {error}")),
            };
            match entry {
                Entry::Doc(stored) => listing.docs.push(stored),
                Entry::Skipped(why) => {
                    listing.problems.push(format!("{shown} skips the entry {name}: it {why}"));
                    listing.skipped.push(raw);
                }
            }
        }
        // Minted once every page the index names is known, so that none is taken twice.
        for index in 0..listing.docs.len() {
            if listing.docs[index].page.is_empty() {
                self.mint_page(&mut listing.docs, index, &mut listing.pages)?;
            }
        }
        Ok(listing)
    }

    /// The doc an index `entry` lists, with the page it keeps, empty when it has none yet.
    /// `earlier` holds the docs read before it. An entry that breaks a rule is [`Entry::Skipped`],
    /// its page left as it is on disk; the error is a page that could not be read.
    fn read_entry(
        &mut self,
        entry: IndexEntry,
        earlier: &[StoredDoc],
        pages: &mut HashMap<String, String>,
        rewrite: &mut bool,
        texts: Texts,
    ) -> Result<Entry, String> {
        let page = match self.entry_page(&entry.page, rewrite) {
            Ok(page) => page,
            Err(error) => return Ok(Entry::Skipped(format!("has an invalid page: {error}"))),
        };
        // The old `files` are file sources, ahead of any `sources`.
        let sources = match entry.files {
            Some(files) => {
                *rewrite = true;
                files.into_iter().map(|path| Source::File { path }).chain(entry.sources).collect()
            }
            None => entry.sources,
        };
        let id = if entry.id.trim().is_empty() {
            *rewrite = true;
            (self.mint)()
        } else {
            entry.id
        };
        let (on_disk, written) = match &page {
            Some(page) => self.page_on_disk(page, texts, pages)?,
            None => (None, false),
        };
        let documentation = match entry.documentation {
            Some(inline) => {
                *rewrite = true;
                inline
            }
            None => on_disk.unwrap_or_default(),
        };
        let details = DocDetails {
            name: entry.name,
            description: entry.description,
            dir: entry.dir,
            sources,
            documentation,
        };
        // A doc read is never refused for its size: a limit applies when writing.
        let doc = match Doc::try_new(DocId::new(id), details, Limits::READ) {
            Ok(doc) => doc,
            Err(error) => {
                // Its page is still on disk, and the entry stays in the index: not removed as unlisted.
                if let Some(page) = &page {
                    pages.remove(page);
                }
                return Ok(Entry::Skipped(format!("is an invalid doc: {error}")));
            }
        };
        let written = written || !doc.documentation().is_empty();
        let page = unshared_page(page, earlier, rewrite);
        Ok(Entry::Doc(StoredDoc { doc, page, written }))
    }

    /// A page's text when the read takes it (and keeps it in `pages`), else whether it has some.
    fn page_on_disk(&self, page: &str, texts: Texts, pages: &mut HashMap<String, String>) -> Result<(Option<String>, bool), String> {
        let layout = &self.layout;
        let path = layout.page_file(page);
        if texts != Texts::Read {
            return Ok((None, has_text(&path)));
        }
        let on_disk = read_page_text(layout, &path)?;
        if let Some(text) = &on_disk {
            pages.insert(page.to_owned(), text.trim().to_owned());
        }
        Ok((on_disk, false))
    }

    /// The page an index entry names, made canonical (`rewrite` is set when that changed it); none
    /// when it names none, an error when the name is not a page's.
    fn entry_page(&self, named: &str, rewrite: &mut bool) -> Result<Option<String>, String> {
        if named.trim().is_empty() {
            return Ok(None);
        }
        let page = self.layout.page_path(named)?;
        *rewrite |= page != named;
        Ok(Some(page))
    }

    /// Gives the doc at `index` an id and a page of its own when it has none. An agent that added
    /// the entry may have written its page there already: it is read, not written over.
    fn mint_page(&self, docs: &mut [StoredDoc], index: usize, pages: &mut HashMap<String, String>) -> Result<(), String> {
        let layout = &self.layout;
        let taken: Vec<&str> = docs.iter().map(|other| other.page.as_str()).collect();
        let page = layout.page_for(&docs[index].doc, &taken);
        let path = layout.page_file(&page);
        if docs[index].doc.documentation().is_empty()
            && let Some(text) = read_page_text(layout, &path)?
        {
            pages.insert(page.clone(), text.trim().to_owned());
            let doc = &docs[index].doc;
            let details = DocDetails {
                documentation: text,
                ..doc.details()
            };
            docs[index].doc =
                Doc::try_new(doc.id().clone(), details, Limits::READ).map_err(|error| format!("{} is not a valid page: {error}", layout.shown(&path)))?;
            docs[index].written = !docs[index].doc.documentation().is_empty();
        }
        docs[index].page = page;
        Ok(())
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
