//! Which site each entry of a page's log belongs to, so that a person's tab shared with an agent
//! for one site answers that site's entries and counts alone ([`crate::page_log`]).
//!
//! A site is [`site_of`] an address: the share's own check. What a page logs belongs to the
//! site of the main-frame document that logged it; the page's frames belong to it too, whatever
//! their own address, since the page is what was shared. Each event is tied to its document by
//! what CDP gives, never by where the tab is when the event arrives, so a line or a request of
//! the page before that ends after the next document committed stays the old site's:
//! - a console line or an exception, by its execution context: one of the main frame is its
//!   document's (the context's origin), one of a frame is the page's that holds the frame; a
//!   context destroyed or cleared is forgotten, and an id two live contexts share (two renderer
//!   processes during a move to another site) is tied to none;
//! - the main frame's document request, by its own address (each hop of a redirect its own);
//!   any other request by the loader of its document (main frame) or by its frame;
//! - a dialog, by its address, when that is the main frame's site now.
//!
//! What cannot be tied (a context, loader or frame never seen, `about:blank`, an opaque origin)
//! has no site: it is answered to the person and to an agent's own page, never on a shared tab.

use crate::client::Event;
use papote_core::plugin::browser::{Problems, site_of};
use serde_json::Value;
use std::collections::{HashMap, VecDeque};
use std::hash::Hash;

/// The most loaders, frames, main-frame execution contexts or other frames' contexts a page
/// remembers the site of; the oldest is forgotten first, and what it logs afterwards has no
/// site.
const MAX_TIES: usize = 512;
/// The most sites whose problems and dropped entries a page counts; past it, the site seen
/// first is forgotten (its counts start again from nothing).
const MAX_SITES: usize = 64;

/// Keys tied to a site, the oldest forgotten past [`MAX_TIES`].
#[derive(Debug)]
struct Ties<K> {
    sites: HashMap<K, Option<String>>,
    order: VecDeque<K>,
}

impl<K> Default for Ties<K> {
    fn default() -> Self {
        Self {
            sites: HashMap::new(),
            order: VecDeque::new(),
        }
    }
}

impl<K: Eq + Hash + Clone> Ties<K> {
    /// Ties `key` to `site`, again when it was already.
    fn tie(&mut self, key: K, site: Option<String>) {
        if self.sites.insert(key.clone(), site).is_none() {
            self.order.push_back(key);
            if self.order.len() > MAX_TIES
                && let Some(old) = self.order.pop_front()
            {
                self.sites.remove(&old);
            }
        }
    }

    fn site(&self, key: &K) -> Option<String> {
        self.sites.get(key).cloned().flatten()
    }
}

/// One execution context the page told of.
#[derive(Debug)]
struct Context {
    /// Its id across processes (CDP's `uniqueId`); `""` when the browser gave none.
    unique: String,
    site: Option<String>,
}

/// The page's live execution contexts, by id. An id is unique within one renderer process only:
/// a move to another site's process may make a context with the id of one still alive in the
/// old process, whose late lines cannot be told from the new one's, so a line of an id two live
/// contexts share has no site. A context destroyed, or every one cleared, is forgotten: what it
/// logs after has no site. The main frame's contexts are counted apart from the other frames',
/// so a page with many frames never pushes them out.
#[derive(Debug, Default)]
struct Contexts {
    live: HashMap<i64, Vec<Context>>,
    /// The main frame's contexts, oldest first, by id and unique id: the oldest is forgotten
    /// past [`MAX_TIES`].
    main: VecDeque<(i64, String)>,
    /// The other frames' contexts, the same way.
    frames: VecDeque<(i64, String)>,
}

impl Contexts {
    /// Context `id` (`unique` across processes) of the main frame or another one, on `site`.
    fn created(&mut self, id: i64, unique: &str, site: Option<String>, main: bool) {
        let contexts = self.live.entry(id).or_default();
        // The same context told again; one without a unique id is never taken for another.
        if let Some(known) = contexts
            .iter_mut()
            .find(|c| !unique.is_empty() && c.unique == unique)
        {
            known.site = site;
            return;
        }
        contexts.push(Context {
            unique: unique.to_owned(),
            site,
        });
        let order = match main {
            true => &mut self.main,
            false => &mut self.frames,
        };
        order.push_back((id, unique.to_owned()));
        let oldest = (order.len() > MAX_TIES)
            .then(|| order.pop_front())
            .flatten();
        if let Some((id, unique)) = oldest {
            self.destroyed(id, &unique);
        }
    }

    /// Context `id` is gone: the one of `unique`, or every one of that id when `unique` is `""`
    /// (which then cannot be told apart).
    fn destroyed(&mut self, id: i64, unique: &str) {
        let Some(contexts) = self.live.get_mut(&id) else {
            return;
        };
        match unique.is_empty() {
            true => contexts.clear(),
            false => contexts.retain(|c| c.unique != unique),
        }
        if contexts.is_empty() {
            self.live.remove(&id);
        }
    }

    /// Every context is gone.
    fn cleared(&mut self) {
        self.live.clear();
        self.main.clear();
        self.frames.clear();
    }

    /// The site of what context `id` logs: none when no live context has that id, or several.
    fn site(&self, id: i64) -> Option<String> {
        match self.live.get(&id).map(Vec::as_slice) {
            Some([one]) => one.site.clone(),
            _ => None,
        }
    }
}

/// What one site of the page counts: its problems, and its entries the log dropped.
#[derive(Debug, Default, Clone, Copy)]
pub(crate) struct Counts {
    pub(crate) problems: Problems,
    pub(crate) dropped: u32,
}

/// The sites of a page's documents, loaders, frames and execution contexts, and each site's
/// counts.
#[derive(Debug, Default)]
pub(crate) struct Sites {
    /// The site of the main frame's document now.
    main: Option<String>,
    /// The main frame's documents, by loader id.
    loaders: Ties<String>,
    /// The page's frames other than the main one, by frame id: the site of the page holding
    /// each when it was attached.
    frames: Ties<String>,
    contexts: Contexts,
    counts: HashMap<String, Counts>,
    /// The sites counted, the first seen first.
    counted: VecDeque<String>,
}

impl Sites {
    /// Learns what `event` tells of the page's documents, frames and contexts.
    pub(crate) fn observe(&mut self, event: &Event, main_frame: &str) {
        let p = &event.params;
        match event.method.as_str() {
            "Page.frameNavigated" => {
                let id = text_at(p, "/frame/id");
                let loader = text_at(p, "/frame/loaderId").to_owned();
                if id == main_frame {
                    self.main = site_of(text_at(p, "/frame/url"));
                    self.loaders.tie(loader, self.main.clone());
                } else if !self.frames.sites.contains_key(id) {
                    let site = self.of_frame(text_at(p, "/frame/parentId"), main_frame);
                    self.frames.tie(id.to_owned(), site);
                }
            }
            "Page.frameAttached" => {
                let site = self.of_frame(text_at(p, "/parentFrameId"), main_frame);
                self.frames.tie(text_at(p, "/frameId").to_owned(), site);
            }
            "Network.requestWillBeSent"
                if text_at(p, "/frameId") == main_frame && text_at(p, "/type") == "Document" =>
            {
                // Its subresources may be told before the commit is.
                let site = site_of(text_at(p, "/request/url"));
                self.loaders.tie(text_at(p, "/loaderId").to_owned(), site);
            }
            "Runtime.executionContextCreated" => {
                let Some(id) = p.pointer("/context/id").and_then(Value::as_i64) else {
                    return;
                };
                let frame = text_at(p, "/context/auxData/frameId");
                let main = frame == main_frame;
                let site = match main {
                    true => site_of(text_at(p, "/context/origin")),
                    false => self.frames.site(&frame.to_owned()),
                };
                let unique = text_at(p, "/context/uniqueId");
                self.contexts.created(id, unique, site, main);
            }
            "Runtime.executionContextDestroyed" => {
                if let Some(id) = p.get("executionContextId").and_then(Value::as_i64) {
                    let unique = text_at(p, "/executionContextUniqueId");
                    self.contexts.destroyed(id, unique);
                }
            }
            "Runtime.executionContextsCleared" => self.contexts.cleared(),
            _ => {}
        }
    }

    /// Forgets every site's counts, and keeps what ties the page's documents, frames and
    /// contexts to their sites: an `open` that loads no new document (a `#fragment` of the
    /// one shown) is told of no new commit nor context, and the lines its document logs after
    /// are still its site's.
    pub(crate) fn clear_counts(&mut self) {
        self.counts.clear();
        self.counted.clear();
    }

    /// The site of the page that holds frame `frame`.
    fn of_frame(&self, frame: &str, main_frame: &str) -> Option<String> {
        match frame == main_frame {
            true => self.main.clone(),
            false => self.frames.site(&frame.to_owned()),
        }
    }

    /// The site of a request event's params `p` (`Network.requestWillBeSent`,
    /// `Network.responseReceived`) whose address is `url`.
    pub(crate) fn of_request(&self, p: &Value, url: &str, main_frame: &str) -> Option<String> {
        let frame = text_at(p, "/frameId");
        match (frame == main_frame, text_at(p, "/type") == "Document") {
            (true, true) => site_of(url),
            (true, false) => self.loaders.site(&text_at(p, "/loaderId").to_owned()),
            (false, _) => self.frames.site(&frame.to_owned()),
        }
    }

    /// The site of what execution context `id` logged.
    pub(crate) fn of_context(&self, id: Option<i64>) -> Option<String> {
        id.and_then(|id| self.contexts.site(id))
    }

    /// The site of a dialog of the document at `url`: the main frame's when it is that one's.
    pub(crate) fn of_dialog(&self, url: &str) -> Option<String> {
        site_of(url).filter(|site| self.main.as_ref() == Some(site))
    }

    /// The counts of `site` now: nothing for a site never counted.
    pub(crate) fn counts(&self, site: &str) -> Counts {
        self.counts.get(site).copied().unwrap_or_default()
    }

    /// Changes the counts of `site` by `change`; nothing for no site.
    pub(crate) fn count(&mut self, site: Option<&str>, change: impl FnOnce(&mut Counts)) {
        let Some(site) = site else {
            return;
        };
        if !self.counts.contains_key(site) {
            if self.counted.len() == MAX_SITES
                && let Some(first) = self.counted.pop_front()
            {
                self.counts.remove(&first);
            }
            self.counted.push_back(site.to_owned());
        }
        change(self.counts.entry(site.to_owned()).or_default());
    }
}

/// The string at `ptr` in `p`, or `""`.
fn text_at<'a>(p: &'a Value, ptr: &str) -> &'a str {
    p.pointer(ptr).and_then(Value::as_str).unwrap_or_default()
}

#[cfg(test)]
#[path = "page_log_site_tests.rs"]
mod tests;
