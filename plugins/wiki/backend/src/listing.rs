//! Reading the wiki: the index `<F>.json` entry by entry, and each doc's page (wiki: Wiki plugin ›
//! Storage). An entry that is no doc is skipped and kept; a page that is not UTF-8 text is read
//! with U+FFFD in place of what could not be read, and marked so that no write replaces it. Each
//! file read is fingerprinted, so a write can tell whether another writer changed it since
//! ([`crate::write`]).

use std::collections::HashMap;
use std::hash::{DefaultHasher, Hasher as _};

use serde::{Deserialize, Serialize};

use crate::doc::{Doc, DocDetails, DocId, Limits, Source, migrated_dir};
use crate::fsio::{has_text, pages_on_disk, read_bytes};
use crate::layout::{Layout, same_page};
use crate::store::{Store, StoredDoc};

/// A doc as the index lists it. Folder, sources and page default to empty, so an older listing
/// still reads. So does an entry without an id or a page (one an agent added, told to leave both
/// out), which gets them the next time it is read.
#[derive(Debug, Serialize, Deserialize)]
pub(crate) struct IndexEntry {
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

/// The files a read saw, each by a fingerprint of its bytes: what a write checks before replacing
/// or removing one, so that a change another writer made meanwhile is not lost.
#[derive(Debug, Default)]
pub(crate) struct Seen {
    /// The index's, `None` when there was none.
    pub(crate) index: Option<u64>,
    /// Each page read, by its path lowercased: `None` when it was not there. A page not here was
    /// not read, and is expected not to be there.
    pub(crate) pages: HashMap<String, Option<u64>>,
}

impl Seen {
    /// What `page` held when it was read.
    pub(crate) fn page(&self, page: &str) -> Option<u64> {
        self.pages.get(&page.to_lowercase()).copied().flatten()
    }

    fn saw(&mut self, page: &str, bytes: Option<&[u8]>) {
        self.pages.insert(page.to_lowercase(), bytes.map(fingerprint));
    }
}

/// A fingerprint of a file's bytes: equal bytes, equal fingerprints, within one run.
pub(crate) fn fingerprint(bytes: &[u8]) -> u64 {
    let mut hasher = DefaultHasher::new();
    hasher.write(bytes);
    hasher.write_usize(bytes.len());
    hasher.finish()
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
    /// The files read, as they were.
    pub(crate) seen: Seen,
    /// The docs whose page is not UTF-8 text, and that page: never written over or moved.
    pub(crate) unreadable: Vec<(DocId, String)>,
    /// The ids this read gave entries that had none: kept only once the listing is written back.
    pub(crate) minted: Vec<DocId>,
}

/// What reading one index entry gave.
enum Entry {
    Doc(StoredDoc),
    /// Not a doc: why.
    Skipped(String),
}

/// Whether a read takes each page's text, or only whether it has some (a listing).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Texts {
    Read,
    Skip,
}

/// A page as a read found it.
enum PageText {
    /// Not there, or not read (a listing): whether it says anything.
    Unread(bool),
    Text(String),
    /// Not UTF-8: what could be read of it.
    Unreadable(String),
}

impl Store {
    /// Reads the listing. No index means no docs yet; a page the index names that is not there is
    /// an empty one.
    pub(crate) fn read_listing(&mut self, texts: Texts) -> Result<Listing, String> {
        let file = self.layout.index_file();
        let mut listing = Listing::default();
        let Some(bytes) = read_bytes(&self.layout, &file)? else {
            return Ok(listing);
        };
        listing.seen.index = Some(fingerprint(&bytes));
        let index: Index = serde_json::from_slice(&bytes).map_err(|error| format!("{} is not a valid doc index: {error}", self.layout.shown(&file)))?;
        let shown = self.layout.shown(&file);
        for (position, raw) in index.docs.into_iter().enumerate() {
            let name = raw["name"].as_str().map_or_else(|| format!("#{}", position + 1), |name| format!("{name:?}"));
            let entry = match serde_json::from_value::<IndexEntry>(raw.clone()) {
                Ok(entry) => self.read_entry(entry, &mut listing, texts)?,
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
                self.mint_page(&mut listing, index)?;
            }
        }
        Ok(listing)
    }

    /// The doc an index `entry` lists, with the page it keeps, empty when it has none yet (or
    /// when an earlier doc of `listing` keeps it: that one's text is not copied). An entry that
    /// breaks a rule is [`Entry::Skipped`], its page left as it is on disk; the error is a page
    /// that could not be read.
    fn read_entry(&mut self, entry: IndexEntry, listing: &mut Listing, texts: Texts) -> Result<Entry, String> {
        let page = match self.entry_page(&entry.page, &mut listing.rewrite) {
            Ok(page) => page,
            Err(error) => return Ok(Entry::Skipped(format!("has an invalid page: {error}"))),
        };
        // Two entries naming one page would write over each other: the later one gets its own.
        let page = page.filter(|page| {
            let shared = listing.docs.iter().any(|other| same_page(&other.page, page));
            listing.rewrite |= shared;
            !shared
        });
        // The old `files` are file sources, ahead of any `sources`.
        let sources = match entry.files {
            Some(files) => {
                listing.rewrite = true;
                files.into_iter().map(|path| Source::File { path }).chain(entry.sources).collect()
            }
            None => entry.sources,
        };
        let minted = entry.id.trim().is_empty();
        let id = if minted { (self.mint)() } else { entry.id };
        listing.rewrite |= minted;
        let on_disk = match &page {
            Some(page) => self.page_on_disk(page, texts, listing)?,
            None => PageText::Unread(false),
        };
        let (on_disk, written, unreadable) = match on_disk {
            PageText::Unread(written) => (String::new(), written, false),
            PageText::Text(text) => (text, false, false),
            PageText::Unreadable(text) => (text, false, true),
        };
        let documentation = match entry.documentation {
            Some(inline) => {
                listing.rewrite = true;
                inline
            }
            None => on_disk,
        };
        // A folder a stricter check now refuses keeps its page readable, under a safe label.
        let dir = match migrated_dir(&entry.dir) {
            Some(dir) => {
                listing.rewrite = true;
                dir
            }
            None => entry.dir,
        };
        let details = DocDetails {
            name: entry.name,
            description: entry.description,
            dir,
            sources,
            documentation,
        };
        // A doc read is never refused for its size: a limit applies when writing.
        let doc = match Doc::try_new(DocId::new(id), details, Limits::READ) {
            Ok(doc) => doc,
            Err(error) => {
                // Its page is still on disk, and the entry stays in the index: not removed as unlisted.
                if let Some(page) = &page {
                    listing.pages.remove(page);
                }
                return Ok(Entry::Skipped(format!("is an invalid doc: {error}")));
            }
        };
        if minted {
            listing.minted.push(doc.id().clone());
        }
        let page = page.unwrap_or_default();
        if unreadable {
            listing.unreadable.push((doc.id().clone(), page.clone()));
        }
        let written = written || !doc.documentation().is_empty();
        Ok(Entry::Doc(StoredDoc { doc, page, written }))
    }

    /// A page as the read takes it: its text (kept in `listing.pages`, its bytes fingerprinted),
    /// else whether it has some.
    fn page_on_disk(&self, page: &str, texts: Texts, listing: &mut Listing) -> Result<PageText, String> {
        let layout = &self.layout;
        let path = layout.page_file(page);
        if texts != Texts::Read {
            return Ok(PageText::Unread(has_text(&path)));
        }
        let bytes = read_bytes(layout, &path)?;
        listing.seen.saw(page, bytes.as_deref());
        let Some(bytes) = bytes else {
            return Ok(PageText::Unread(false));
        };
        let read = match String::from_utf8(bytes) {
            Ok(text) => PageText::Text(text),
            Err(error) => {
                eprintln!(
                    "wiki: {} is not UTF-8 text; it is shown as far as it reads, and not written over",
                    layout.shown(&path)
                );
                PageText::Unreadable(String::from_utf8_lossy(error.as_bytes()).into_owned())
            }
        };
        if let PageText::Text(text) | PageText::Unreadable(text) = &read {
            listing.pages.insert(page.to_owned(), text.trim().to_owned());
        }
        Ok(read)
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

    /// Gives the doc at `index` a page of its own. An agent that added the entry without one may
    /// have written its page at the name the rule gives already: when the doc has no text, that
    /// file (if UTF-8 text) is read as its page, not written over. A doc that has text (an old
    /// entry's inline page) never takes the name of a file on disk: it gets the next free one.
    fn mint_page(&self, listing: &mut Listing, index: usize) -> Result<(), String> {
        let layout = &self.layout;
        let has_text = !listing.docs[index].doc.documentation().is_empty();
        let mut taken: Vec<String> = listing.docs.iter().map(|other| other.page.clone()).collect();
        if has_text {
            taken.extend(pages_on_disk(layout)?);
        }
        loop {
            let page = layout.page_for(&listing.docs[index].doc, &taken.iter().map(String::as_str).collect::<Vec<_>>());
            if has_text {
                listing.docs[index].page = page;
                return Ok(());
            }
            let path = layout.page_file(&page);
            let bytes = read_bytes(layout, &path)?;
            listing.seen.saw(&page, bytes.as_deref());
            let text = match bytes.map(String::from_utf8) {
                None => String::new(),
                Some(Ok(text)) => text,
                // Not a page this doc can take as its own: the next name.
                Some(Err(_)) => {
                    taken.push(page);
                    continue;
                }
            };
            if !text.is_empty() {
                listing.pages.insert(page.clone(), text.trim().to_owned());
                let doc = &listing.docs[index].doc;
                let details = DocDetails {
                    documentation: text,
                    ..doc.details()
                };
                listing.docs[index].doc =
                    Doc::try_new(doc.id().clone(), details, Limits::READ).map_err(|error| format!("{} is not a valid page: {error}", layout.shown(&path)))?;
                listing.docs[index].written = !listing.docs[index].doc.documentation().is_empty();
            }
            listing.docs[index].page = page;
            return Ok(());
        }
    }
}

impl Listing {
    /// The pages the skipped entries name, checked as paths; an entry with no readable page names none.
    pub(crate) fn skipped_pages(&self, layout: &Layout) -> Vec<String> {
        let named = self.skipped.iter().filter_map(|raw| raw["page"].as_str());
        named.filter_map(|raw| layout.page_path(raw).ok()).collect()
    }
}
