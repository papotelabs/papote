//! The short title of an agent's session (wiki: Terminal plugin, The person's control): the
//! tab, the header ("Opened by an agent: <title>") and other agents' `list_sessions` name an
//! agent's session by its conversation's title. It is read when the sessions are listed, so a
//! conversation renamed after the create shows its new name; never copied into the session.
//!
//! The title is the person's text, shown where output never goes: it is capped at
//! [`TITLE_CHARS`] characters and stripped of control characters ([`short_title`]).

use async_trait::async_trait;
use papote_core::ids::ConversationId;
use papote_core::store::Store;
use std::sync::Arc;

/// The longest title given, in characters.
pub const TITLE_CHARS: usize = 60;

/// Where a conversation's current title is read.
#[async_trait]
pub trait ConversationTitles: Send + Sync {
    /// The title of `conversation` now, raw; `None` when it has none or it cannot be read
    /// (unknown, deleted, the store failing).
    async fn title(&self, conversation: &ConversationId) -> Option<String>;
}

/// No titles: a host in tests, or one the server has not bound to its store.
pub struct NoTitles;

#[async_trait]
impl ConversationTitles for NoTitles {
    async fn title(&self, _: &ConversationId) -> Option<String> {
        None
    }
}

/// The titles the store holds: what `papote.rename` and the first message set.
pub struct StoreTitles(pub Arc<dyn Store>);

#[async_trait]
impl ConversationTitles for StoreTitles {
    async fn title(&self, conversation: &ConversationId) -> Option<String> {
        let found = self.0.conversation(conversation).await.ok()??;
        Some(found.title)
    }
}

/// `title` as a session row gives it: control characters dropped, surrounding blanks trimmed,
/// at most [`TITLE_CHARS`] characters; `None` when nothing is left.
pub fn short_title(title: &str) -> Option<String> {
    let clean: String = title.chars().filter(|c| !c.is_control()).collect();
    let short: String = clean.trim().chars().take(TITLE_CHARS).collect();
    let short = short.trim_end();
    (!short.is_empty()).then(|| short.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_title_is_capped_and_stripped_of_control_characters() {
        assert_eq!(
            short_title("Fix\u{1b}[31m the\tbuild\n"),
            Some("Fix[31m thebuild".into())
        );
        let long = "é".repeat(80);
        assert_eq!(
            short_title(&long).map(|t| t.chars().count()),
            Some(TITLE_CHARS)
        );
        assert_eq!(short_title(" \n\u{7} "), None);
        assert_eq!(short_title(""), None);
    }
}
