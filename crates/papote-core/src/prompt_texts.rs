//! The exact texts behind the fingerprints of [`crate::prompt_sources`]: the whole system
//! prompt a model call sent and each instruction file as read, kept by the store under their
//! fingerprint, so the person can read what an agent was given long after the files changed.
//!
//! Content-addressed: a text is kept once, however many calls were given it. A store writes the
//! texts in the transaction of the message whose record names them
//! ([`crate::store::ChangeSet::prompt_texts`]) and drops a text once no message names its
//! fingerprint any more (its conversation purged, its message removed or saved again with
//! another record). A call recorded before texts were kept has a record and no text:
//! [`PromptTextStore::prompt_text`] answers `None`.
//!
//! **A file is kept whole**, as its fingerprint is taken, even when only some of its blocks
//! were written (the rules, the permissions text: [`crate::prompt_sources`]); what the model
//! read of it is in the whole prompt, kept beside it.
//!
//! **Line ends:** a text is kept as sent or as read. [`fingerprint`] reads `\r\n` as `\n`, so
//! two texts that differ only there share a fingerprint, and the first one kept stays.

use crate::ids::ConversationId;
use crate::instructions::Layers;
use crate::prompt_sources::{
    CONFIGURED_RULES, PERMISSIONS_FILE, PromptSource, PromptSourceKind, PromptSources, RULES_FILE,
    fingerprint, included,
};
use crate::store::StoreError;
use async_trait::async_trait;
use std::sync::Arc;

/// How many hex digits a fingerprint has: git's SHA-1 blob id.
pub const FINGERPRINT_DIGITS: usize = 40;

/// Whether `text` has the shape of a [`fingerprint`]: [`FINGERPRINT_DIGITS`] lowercase hex
/// digits. What a request for a kept text is checked against before the store is asked.
pub fn is_fingerprint(text: &str) -> bool {
    text.len() == FINGERPRINT_DIGITS && text.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

/// A text to keep under its fingerprint.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PromptText {
    /// [`fingerprint`] of `text`: what a message's record names it by.
    pub fingerprint: String,
    /// The text, whole, as sent or as read.
    pub text: Arc<str>,
}

impl PromptText {
    /// `text` under its own fingerprint.
    pub fn of(text: &str) -> Self {
        Self {
            fingerprint: fingerprint(text),
            text: text.into(),
        }
    }
}

/// One file that went into the instructions, with the whole text its fingerprint was taken
/// from: what an agent carries of the file its instructions were read from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SourceText {
    /// The file and the fingerprint of `text`.
    pub source: PromptSource,
    /// The file's whole text as read (as compiled in, for a shipped file).
    pub text: Arc<str>,
}

impl SourceText {
    /// A file shipped with Papote ([`PromptSource::papote`]).
    pub fn papote(kind: PromptSourceKind, path: &str, text: &str) -> Self {
        Self::new(PromptSource::papote(kind, path, text), text)
    }

    /// A file of the workspace ([`PromptSource::workspace`]).
    pub fn workspace(kind: PromptSourceKind, path: &str, text: &str) -> Self {
        Self::new(PromptSource::workspace(kind, path, text), text)
    }

    /// A file plugin `plugin` lends ([`PromptSource::plugin`]).
    pub fn plugin(kind: PromptSourceKind, plugin: &str, path: &str, text: &str) -> Self {
        Self::new(PromptSource::plugin(kind, plugin, path, text), text)
    }

    fn new(source: PromptSource, text: &str) -> Self {
        Self {
            source,
            text: text.into(),
        }
    }
}

/// The files that went into the instructions of one model call ([`included`]), and the text of
/// each: what the call's record is made from once the text sent is known.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct IncludedFiles {
    /// The files, in the order they are written.
    pub sources: Vec<PromptSource>,
    /// The text of each file of `sources`, under the fingerprint its entry carries.
    pub texts: Vec<PromptText>,
}

impl IncludedFiles {
    /// The files `layers` render and their texts, `agent` being the file the agent's own text
    /// came from (named only when that text is written, as [`included`] says).
    pub fn of(layers: &Layers, agent: Option<&SourceText>) -> Self {
        let sources = included(layers, agent.map(|a| &a.source));
        let texts = sources
            .iter()
            .filter_map(|source| {
                let text: Arc<str> = match source.kind {
                    PromptSourceKind::Rules if source.path == CONFIGURED_RULES => {
                        layers.rules.as_str().into()
                    }
                    PromptSourceKind::Rules => RULES_FILE.into(),
                    PromptSourceKind::Permissions => PERMISSIONS_FILE.into(),
                    PromptSourceKind::WorkspaceInstructions => {
                        layers.workspace.as_ref()?.instructions.as_deref()?.into()
                    }
                    PromptSourceKind::Agent => agent?.text.clone(),
                };
                Some(PromptText {
                    fingerprint: source.fingerprint.clone(),
                    text,
                })
            })
            .collect();
        Self { sources, texts }
    }

    /// The record of the call that sent `system`, and the texts to keep with the message that
    /// carries it: each file's, then `system` whole.
    pub fn record(self, system: &str) -> (PromptSources, Vec<PromptText>) {
        let record = PromptSources::new(system, self.sources);
        let mut texts = self.texts;
        texts.push(PromptText {
            fingerprint: record.fingerprint.clone(),
            text: system.into(),
        });
        (record, texts)
    }
}

/// Where the kept texts are read from. Written through [`crate::store::Store::commit`]
/// ([`crate::store::ChangeSet::prompt_texts`]), never here, so a text and the message naming
/// it are saved together or not at all.
#[async_trait]
pub trait PromptTextStore: Send + Sync {
    /// The text kept under `fingerprint`, when a message of `conversation` names it (as the
    /// fingerprint of its whole prompt or of one of its files). `None` when no message of that
    /// conversation names it, so a text is read only through a conversation it was given in, or
    /// when it is not kept: the call was recorded before texts were.
    async fn prompt_text(
        &self,
        conversation: &ConversationId,
        fingerprint: &str,
    ) -> Result<Option<String>, StoreError>;
}

#[cfg(test)]
#[path = "prompt_texts_tests.rs"]
mod tests;
