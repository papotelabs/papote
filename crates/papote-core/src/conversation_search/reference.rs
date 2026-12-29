//! The search over records in memory: what [`crate::store::Store::search_conversations`] answers
//! by default, and the order every store ranks by.

use super::fold::fold;
use super::query::SearchQuery;
use super::snippet::snippet_of;
use super::text::searchable;
use super::{ConversationHit, ConversationSearchAnswer, LIMIT_MAX};
use crate::conversation::Conversation;
use crate::message::Message;

/// A conversation that matches, before the hits are cut to the limit. `message` is whatever
/// the store needs to write the excerpt later: only the hits answered get one.
#[derive(Debug, Clone, PartialEq)]
pub struct Found<M> {
    /// The hit, without its excerpt.
    pub hit: ConversationHit,
    /// Whether the title matches.
    pub in_title: bool,
    /// Its newest matching message, when one matches.
    pub message: Option<M>,
}

/// `found` in the order answered: title matches first, then message matches, the newest
/// activity first within each (and the newest conversation first at the same instant), cut to
/// `limit` (read as 1 to [`LIMIT_MAX`]); with how many there were in all.
pub fn rank<M>(mut found: Vec<Found<M>>, limit: u32) -> (Vec<Found<M>>, u32) {
    let total = u32::try_from(found.len()).unwrap_or(u32::MAX);
    found.sort_by(|a, b| {
        (b.in_title, b.hit.last_activity, &b.hit.id).cmp(&(
            a.in_title,
            a.hit.last_activity,
            &a.hit.id,
        ))
    });
    found.truncate(limit.clamp(1, LIMIT_MAX) as usize);
    (found, total)
}

/// Whether `conversation`'s title matches `query`.
pub fn title_matches(conversation: &Conversation, query: &SearchQuery) -> bool {
    query.matches(&fold(&conversation.title))
}

/// The hit of `conversation` whose title alone is known to match or not.
pub fn hit_of(conversation: &Conversation) -> ConversationHit {
    ConversationHit::new(
        conversation.id.clone(),
        conversation.title.clone(),
        conversation.state,
        conversation.updated_at,
    )
}

/// The conversations of `listed` that match `query`, each with its messages: the reference
/// every store's search agrees with. `listed` is what the workspace's list shows.
pub fn find(
    listed: &[(Conversation, Vec<Message>)],
    query: &SearchQuery,
    limit: u32,
) -> ConversationSearchAnswer {
    let mut found = Vec::new();
    for (conversation, messages) in listed {
        let in_title = title_matches(conversation, query);
        // The newest matching message: ids sort by creation time.
        let message = messages
            .iter()
            .filter_map(|m| searchable(m).map(|text| (&m.id, text)))
            .filter(|(_, text)| query.matches(&fold(text)))
            .max_by(|a, b| a.0.cmp(b.0))
            .map(|(_, text)| text);
        if in_title || message.is_some() {
            found.push(Found {
                hit: hit_of(conversation),
                in_title,
                message,
            });
        }
    }
    let (top, total) = rank(found, limit);
    let results = top
        .into_iter()
        .map(|f| {
            let snippet = f.message.and_then(|text| snippet_of(&text, query));
            f.hit.with_snippet(snippet)
        })
        .collect();
    ConversationSearchAnswer::new(results, total)
}
