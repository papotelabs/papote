//! Answering a search from the index.
//!
//! 1. The workspace's conversations are read as its list reads them, and their titles matched.
//! 2. The conversations holding a matching message are found: through the trigram index when
//!    the query has a word of three characters or more (its shorter words are then checked on
//!    the rows found); else, as trigrams cannot answer, by reading each conversation's rows,
//!    newest first, up to its first match, within [`SCAN_MAX_BYTES`] for the whole search. An
//!    answer that stopped before it read every conversation its title does not match is
//!    `partial`: its `total` is a lower bound.
//! 3. They are ranked and cut to the limit ([`rank`]).
//! 4. Only the hits answered get their excerpt: the newest matching message is read back from
//!    `messages` and cut around the match. Without the index, finding it reads from what is
//!    left of [`SCAN_MAX_BYTES`]; once that is spent, the excerpt is of the message step 2
//!    found.
//!
//! All in one read transaction, so the list and the index are those of one instant.

use super::{SEQ_BITS, rows_of};
use crate::{backend, decode};
use papote_core::conversation::Conversation;
use papote_core::conversation_search::{
    ConversationSearchAnswer, Found, HitSnippet, SearchQuery, hit_of, rank, searchable, snippet_of,
    title_matches,
};
use papote_core::message::Message;
use papote_core::store::StoreError;
use rusqlite::types::Value;
use rusqlite::{Connection, OptionalExtension, params, params_from_iter};
use std::collections::{HashMap, HashSet};

/// The folded text a search of short words alone may read, its rows and its excerpts' alike,
/// before it stops looking into messages: the conversations not reached by then are matched by
/// their title only. A word of one or two characters is in most messages, so the first rows
/// read nearly always settle a conversation; the bound is for the rare pair of letters, which
/// would otherwise read every message of the workspace.
pub(crate) const SCAN_MAX_BYTES: usize = 24 * 1024 * 1024;

/// The fewest characters of a word the trigram index can find.
const TRIGRAM: usize = 3;

/// The words of a query, by how they are found.
struct Terms<'a> {
    /// The FTS5 expression of the words the index finds, each a quoted string (a `"` doubled),
    /// so nothing typed is read as an operator; `None` when every word is too short.
    indexed: Option<String>,
    /// The words checked on the text itself.
    short: Vec<&'a str>,
}

impl<'a> Terms<'a> {
    fn of(query: &'a SearchQuery) -> Self {
        let (long, short): (Vec<&str>, Vec<&str>) = query
            .words()
            .iter()
            .map(String::as_str)
            .partition(|w| w.chars().count() >= TRIGRAM);
        let quoted: Vec<String> = long
            .iter()
            .map(|w| format!("\"{}\"", w.replace('"', "\"\"")))
            .collect();
        Self {
            indexed: (!quoted.is_empty()).then(|| quoted.join(" AND ")),
            short,
        }
    }

    /// ` AND instr(text, ?n) > 0` for each short word, their parameters numbered from `from`.
    fn short_sql(&self, from: usize) -> String {
        (0..self.short.len())
            .map(|i| format!(" AND instr(text, ?{}) > 0", from + i))
            .collect()
    }

    fn short_values(&self) -> impl Iterator<Item = Value> + '_ {
        self.short.iter().map(|w| Value::Text((*w).to_owned()))
    }

    /// Whether every short word is in `folded`.
    fn short_in(&self, folded: &str) -> bool {
        self.short.iter().all(|w| folded.contains(w))
    }
}

/// The conversations of workspace `slug` matching `query`, the best `limit` first.
pub(crate) fn search(
    conn: &mut Connection,
    slug: &str,
    query: &SearchQuery,
    limit: u32,
) -> Result<ConversationSearchAnswer, StoreError> {
    search_within(conn, slug, query, limit, SCAN_MAX_BYTES)
}

/// [`search`], a search of short words alone reading at most `budget` bytes of folded text.
pub(crate) fn search_within(
    conn: &mut Connection,
    slug: &str,
    query: &SearchQuery,
    limit: u32,
    budget: usize,
) -> Result<ConversationSearchAnswer, StoreError> {
    let tx = conn.transaction().map_err(backend)?;
    let terms = Terms::of(query);
    let listed = listed(&tx, slug)?;
    let by_index = match &terms.indexed {
        Some(expr) => Some(indexed_numbers(&tx, expr, &terms)?),
        None => None,
    };
    let mut scan = Scan {
        budget,
        found: HashMap::new(),
    };
    // Whether a conversation its title does not match was left unread.
    let mut partial = false;
    let mut found = Vec::new();
    for (conversation, number) in &listed {
        let in_title = title_matches(conversation, query);
        let in_message = match (number, &by_index) {
            (None, _) => false,
            (Some(n), Some(numbers)) => numbers.contains(n),
            // Nothing left to read, and nothing more to learn of the answer.
            (Some(_), None) if scan.budget == 0 && (partial || in_title) => false,
            (Some(n), None) => match scan_matches(&tx, *n, &terms, &mut scan.budget)? {
                Scanned::Match(row) => {
                    scan.found.insert(*n, row);
                    true
                }
                Scanned::Absent => false,
                Scanned::Stopped => {
                    partial |= !in_title;
                    false
                }
            },
        };
        if in_title || in_message {
            found.push(Found {
                hit: hit_of(conversation),
                in_title,
                message: number.filter(|_| in_message),
            });
        }
    }
    let (top, total) = rank(found, limit);
    let mut results = Vec::with_capacity(top.len());
    for f in top {
        let snippet = match f.message {
            Some(number) => snippet(&tx, number, &terms, query, &mut scan)?,
            None => None,
        };
        results.push(f.hit.with_snippet(snippet));
    }
    Ok(ConversationSearchAnswer::new(results, total).with_partial(partial))
}

/// The conversations the list of `slug` shows ([`papote_core::store::Store::conversations`]:
/// not pending deletion, no automation's hidden run, a body that still decodes), newest
/// activity first, each with its number in the index when it has rows there.
fn listed(tx: &Connection, slug: &str) -> Result<Vec<(Conversation, Option<i64>)>, StoreError> {
    let mut stmt = tx
        .prepare_cached(
            "SELECT c.body, s.number FROM conversations c \
             LEFT JOIN search_conversations s ON s.id = c.id \
             WHERE c.workspace = ?1 AND c.deleted_at IS NULL AND json_valid(c.body) \
             AND json_extract(c.body, '$.automation') IS NULL",
        )
        .map_err(backend)?;
    let mut rows = stmt.query([slug]).map_err(backend)?;
    let mut out = Vec::new();
    while let Some(row) = rows.next().map_err(backend)? {
        let body = row.get_ref(0).map_err(backend)?.as_str().map_err(backend)?;
        // One that no longer decodes is skipped by the list too.
        if let Ok(conversation) = decode::<Conversation>(body) {
            out.push((conversation, row.get(1).map_err(backend)?));
        }
    }
    // Newest first: a search of short words spends what it may read on these first.
    out.sort_by(|a, b| (b.0.updated_at, &b.0.id).cmp(&(a.0.updated_at, &a.0.id)));
    Ok(out)
}

/// The numbers of the conversations with a row matching `expr` and every short word, in one
/// pass over the matching rows. (Seeking once per conversation instead, past its first match,
/// measured two to six times slower: each seek reads the words' doclists again.)
fn indexed_numbers(
    tx: &Connection,
    expr: &str,
    terms: &Terms<'_>,
) -> Result<HashSet<i64>, StoreError> {
    let sql = format!(
        "SELECT rowid FROM search_fts WHERE search_fts MATCH ?1{}",
        terms.short_sql(2)
    );
    let values = std::iter::once(Value::Text(expr.to_owned())).chain(terms.short_values());
    let mut stmt = tx.prepare_cached(&sql).map_err(backend)?;
    let mut rows = stmt.query(params_from_iter(values)).map_err(backend)?;
    let mut numbers = HashSet::new();
    // Rows come in rowid order, so a conversation's follow each other.
    let mut last = None;
    while let Some(row) = rows.next().map_err(backend)? {
        let number = row.get::<_, i64>(0).map_err(backend)? >> SEQ_BITS;
        if last != Some(number) {
            numbers.insert(number);
            last = Some(number);
        }
    }
    Ok(numbers)
}

/// Spends on `budget` a text of `len` bytes just read (at least one, so an empty row counts).
fn charge(budget: &mut usize, len: usize) {
    *budget = budget.saturating_sub(len.max(1));
}

/// What the scan of one conversation's rows learnt.
enum Scanned {
    /// This row holds every short word.
    Match(i64),
    /// No row does: every one was read.
    Absent,
    /// The budget ran out before every row was read: one left may match.
    Stopped,
}

/// Whether conversation rows `first..=last` hold any text, through `search_messages`' index on
/// `row`: no text is read, so nothing is charged.
fn has_rows(tx: &Connection, first: i64, last: i64) -> Result<bool, StoreError> {
    tx.prepare_cached("SELECT EXISTS (SELECT 1 FROM search_messages WHERE row BETWEEN ?1 AND ?2)")
        .map_err(backend)?
        .query_row(params![first, last], |r| r.get(0))
        .map_err(backend)
}

/// The rows of conversation `number` read from the last written until one holds every (short)
/// word, and none once `budget` is spent. Each row read is charged, the matching one too.
fn scan_matches(
    tx: &Connection,
    number: i64,
    terms: &Terms<'_>,
    budget: &mut usize,
) -> Result<Scanned, StoreError> {
    let (first, last) = rows_of(number);
    let stopped = |tx: &Connection, last: i64| -> Result<Scanned, StoreError> {
        Ok(if has_rows(tx, first, last)? {
            Scanned::Stopped
        } else {
            Scanned::Absent
        })
    };
    if *budget == 0 {
        return stopped(tx, last);
    }
    let mut stmt = tx
        .prepare_cached(
            "SELECT rowid, text FROM search_fts WHERE rowid BETWEEN ?1 AND ?2 \
             ORDER BY rowid DESC",
        )
        .map_err(backend)?;
    let mut rows = stmt.query(params![first, last]).map_err(backend)?;
    while let Some(row) = rows.next().map_err(backend)? {
        let rowid: i64 = row.get(0).map_err(backend)?;
        let text = row.get_ref(1).map_err(backend)?.as_str().map_err(backend)?;
        charge(budget, text.len());
        if terms.short_in(text) {
            return Ok(Scanned::Match(rowid));
        }
        if *budget == 0 {
            // Spent on this row: unread are only those before it, if any.
            return stopped(tx, rowid - 1);
        }
    }
    Ok(Scanned::Absent)
}

/// The excerpt of the newest message of conversation `number` that matches: ids sort by
/// creation time, which a row's place in the index need not follow (the backfill reads old
/// messages while new ones are written).
fn snippet(
    tx: &Connection,
    number: i64,
    terms: &Terms<'_>,
    query: &SearchQuery,
    scan: &mut Scan,
) -> Result<Option<HitSnippet>, StoreError> {
    let (first, last) = rows_of(number);
    let mut messages: Vec<(String, i64)> = {
        let mut stmt = tx
            .prepare_cached(
                "SELECT message_id, row FROM search_messages WHERE row BETWEEN ?1 AND ?2",
            )
            .map_err(backend)?;
        let rows = stmt
            .query_map(params![first, last], |r| Ok((r.get(0)?, r.get(1)?)))
            .map_err(backend)?;
        rows.collect::<Result<_, _>>().map_err(backend)?
    };
    messages.sort_by(|a, b| b.0.cmp(&a.0));
    let newest = match &terms.indexed {
        Some(expr) => {
            let sql = format!(
                "SELECT rowid FROM search_fts WHERE search_fts MATCH ?1 \
                 AND rowid BETWEEN ?2 AND ?3{}",
                terms.short_sql(4)
            );
            let values = [
                Value::Text(expr.clone()),
                Value::Integer(first),
                Value::Integer(last),
            ]
            .into_iter()
            .chain(terms.short_values());
            let mut stmt = tx.prepare_cached(&sql).map_err(backend)?;
            let rows = stmt
                .query_map(params_from_iter(values), |r| r.get::<_, i64>(0))
                .map_err(backend)?;
            let matching: HashSet<i64> = rows.collect::<Result<_, _>>().map_err(backend)?;
            messages.into_iter().find(|(_, row)| matching.contains(row))
        }
        None => newest_scanned(tx, number, messages, terms, scan)?,
    };
    let Some((id, _)) = newest else {
        return Ok(None);
    };
    let body: Option<String> = tx
        .prepare_cached("SELECT body FROM messages WHERE id = ?1")
        .map_err(backend)?
        .query_row([id], |r| r.get(0))
        .optional()
        .map_err(backend)?;
    Ok(body
        .and_then(|b| decode::<Message>(&b).ok())
        .and_then(|m| searchable(&m))
        .and_then(|text| snippet_of(&text, query)))
}

/// What a search of short words alone reads with: the bytes of folded text it may still read,
/// and the matching row the scan of each conversation found ([`scan_matches`]).
struct Scan {
    budget: usize,
    found: HashMap<i64, i64>,
}

/// Of `messages` (conversation `number`'s, newest first), the first holding every short word,
/// each text read charged on the budget. Once it is spent, the row the scan found: a matching
/// message, the newest unless the index wrote rows out of order, so a hit found by a message
/// always shows one.
fn newest_scanned(
    tx: &Connection,
    number: i64,
    messages: Vec<(String, i64)>,
    terms: &Terms<'_>,
    scan: &mut Scan,
) -> Result<Option<(String, i64)>, StoreError> {
    let mut stmt = tx
        .prepare_cached("SELECT text FROM search_fts WHERE rowid = ?1")
        .map_err(backend)?;
    for (id, row) in &messages {
        if scan.budget == 0 {
            break;
        }
        let read = stmt
            .query_row([row], |r| {
                let text = r.get_ref(0)?.as_str()?;
                Ok((text.len(), terms.short_in(text)))
            })
            .optional()
            .map_err(backend)?;
        let Some((len, holds)) = read else {
            continue;
        };
        charge(&mut scan.budget, len);
        if holds {
            return Ok(Some((id.clone(), *row)));
        }
    }
    let found = scan.found.get(&number).copied();
    Ok(found.and_then(|found| messages.into_iter().find(|(_, row)| *row == found)))
}
