//! Searching a workspace's conversations by title and by message text (`conversation.search`,
//! the header search of the shell).
//!
//! **What matches.** Every word of the query must be found, as a substring, in the title or in
//! one same message, case and accents ignored ([`fold`], the palette's command matching). A
//! conversation is one hit however many of its messages match.
//!
//! **What is searched.** What the person reads as conversation text ([`searchable`]): the
//! person's messages and the agents' prose, a nested run's included, as the conversation view
//! shows them. Never tool calls, tool results, reasoning or attachments.
//!
//! **Order.** Conversations whose title matches first, then those only a message matches; the
//! newest activity first within each.
//!
//! Pure: [`find`] is the reference a store's default [`crate::store::Store::search_conversations`]
//! runs over its records, and an indexed store must answer the same.

mod fold;
mod query;
mod reference;
mod snippet;
mod text;

#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_snippet;

pub use fold::{FOLD_VERSION, fold};
pub use query::{QUERY_MAX_CHARS, SearchQuery};
pub use reference::{Found, find, hit_of, rank, title_matches};
pub use snippet::{SNIPPET_MAX_CHARS, snippet_of};
pub use text::{TEXT_MAX_CHARS, searchable};

use crate::conversation::ConversationState;
use crate::ids::ConversationId;
use crate::time::Timestamp;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

/// The most hits one `conversation.search` answers; a larger `limit` is read as this.
pub const LIMIT_MAX: u32 = 100;

/// One conversation found by `conversation.search`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct ConversationHit {
    /// The conversation.
    pub id: ConversationId,
    /// Its title, as its header holds it.
    pub title: String,
    /// What it waits for, as in the conversation list; an ended one is found too.
    pub state: ConversationState,
    /// When it last changed: its header's `updatedAt`, which the list shows and sorts by.
    pub last_activity: Timestamp,
    /// The text around the match in its newest matching message (a search of short words alone
    /// that ran out of what it may read shows the matching message it found); `null` when only
    /// the title matched.
    #[ts(inline)]
    pub snippet: Option<HitSnippet>,
}

impl ConversationHit {
    /// A hit whose title alone matched.
    pub fn new(
        id: ConversationId,
        title: impl Into<String>,
        state: ConversationState,
        last_activity: Timestamp,
    ) -> Self {
        Self {
            id,
            title: title.into(),
            state,
            last_activity,
            snippet: None,
        }
    }

    /// The same hit with the matching message's text.
    pub fn with_snippet(mut self, snippet: Option<HitSnippet>) -> Self {
        self.snippet = snippet;
        self
    }
}

/// An excerpt of a matching message, on one line, with where the match stands in it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct HitSnippet {
    /// The excerpt: runs of white space made one space, `…` where the message goes on before
    /// or after. Plain text, never Markdown to render.
    pub text: String,
    /// Where the first match starts in `text`, in UTF-16 code units (a JavaScript string index).
    pub start: u32,
    /// Where it ends, exclusive, in UTF-16 code units; never before `start`.
    pub end: u32,
}

impl HitSnippet {
    /// An excerpt with its match from `start` to `end`, in UTF-16 code units.
    pub fn new(text: impl Into<String>, start: u32, end: u32) -> Self {
        Self {
            text: text.into(),
            start,
            end,
        }
    }
}

/// `conversation.search` result.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct ConversationSearchAnswer {
    /// The hits, best first, at most the `limit` asked.
    pub results: Vec<ConversationHit>,
    /// How many conversations match in all, whatever the `limit`; when `partial`, how many
    /// were found before the search stopped looking into messages, so at least that many.
    pub total: u32,
    /// Whether a search of short words alone used up what it may read before it reached every
    /// conversation its title did not match: those it left out may still hold a match, so
    /// `total` is then a lower bound. `false` for any other search.
    pub partial: bool,
}

impl ConversationSearchAnswer {
    /// An answer of `results` out of `total` matching conversations, every one looked into.
    pub fn new(results: Vec<ConversationHit>, total: u32) -> Self {
        Self {
            results,
            total,
            partial: false,
        }
    }

    /// The same answer, `partial` when the search stopped before it looked into every
    /// conversation.
    pub fn with_partial(mut self, partial: bool) -> Self {
        self.partial = partial;
        self
    }
}
