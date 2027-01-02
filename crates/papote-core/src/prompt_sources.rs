//! Which instruction files made the instructions of a model call ([`PromptSources`]), each with
//! a fingerprint of its text, so the person (in the conversation) and the teacher
//! (`papote.read_conversation`) can tell what text an agent was given, and find that exact
//! version of a committed file.
//!
//! Only the files that went in are named, in the order [`crate::instructions::Layers::render`]
//! writes them: Papote's rules, the permissions text (in a workspace), the workspace's
//! `.papote/instructions.md` (when it says something) and the agent's own file. The parts Papote
//! writes from data (the workspace, its plugins, their notes, the MCP links, the unattended
//! block, the approval level's sentence of the permissions text) have no entry: the fingerprint
//! of the whole prompt covers them.
//!
//! **A file's fingerprint is the whole file's, even when only part of it was written.** The
//! rules, the permissions text and the workspace's `.papote/instructions.md` (named only when
//! some of it is written) hold blocks written only where their conditions hold
//! ([`crate::conditions`]) and notes never written, and the permissions text's `{level}` line
//! becomes the level's sentence: the entry names the file and the version of it that was read,
//! so git finds that blob, while the text the model was given is the whole prompt's, kept under
//! [`PromptSources::fingerprint`].

use crate::agent_file::AgentOrigin;
use crate::instructions::Layers;
use serde::{Deserialize, Serialize};
use sha1::{Digest, Sha1};
use ts_rs::TS;

/// Papote's rules as shipped, untrimmed: what [`crate::agents::RULES`] is the trimmed text of,
/// and what its fingerprint is taken from, so it is the blob git holds.
pub const RULES_FILE: &str = include_str!("rules.md");

/// The permissions text as shipped, whole: what [`crate::permission_text::render`] writes
/// from, and what its fingerprint is taken from.
pub const PERMISSIONS_FILE: &str = include_str!("permissions.md");

/// Where the permissions text is in Papote's repository, from its top, `/`-separated.
pub const PERMISSIONS_SOURCE: &str = "crates/papote-core/src/permissions.md";

/// The path named for rules that are not the shipped file: an engine configured with other
/// text (a test, an embedder). Its fingerprint is still that text's.
pub const CONFIGURED_RULES: &str = "(the engine's configured rules)";

/// How many hex digits of a fingerprint a short form keeps: enough for git to find the blob.
pub const SHORT_DIGITS: usize = 12;

/// The git blob id of `text`: the SHA-1 of `blob <length>\0` then its bytes, in 40 lowercase
/// hex digits, so `git log --all --find-object=<id>` finds the commits holding that version.
///
/// **CRLF:** every `\r\n` is turned to `\n` first. A checkout on Windows may have CRLF line
/// ends where the repository stores LF (`core.autocrlf`), and a shipped file compiled from such
/// a checkout must still give the id of the blob committed; a lone `\r` is kept.
pub fn fingerprint(text: &str) -> String {
    let text = text.replace("\r\n", "\n");
    // SHA-1 is git's own object id, not a security measure: the id must match git's to be found.
    let mut hash = Sha1::new(); // NOSONAR
    hash.update(format!("blob {}\0", text.len()).as_bytes());
    hash.update(text.as_bytes());
    hash.finalize().iter().map(|b| format!("{b:02x}")).collect()
}

/// The first [`SHORT_DIGITS`] of `fingerprint` (the whole of a shorter one).
pub fn short(fingerprint: &str) -> &str {
    fingerprint.get(..SHORT_DIGITS).unwrap_or(fingerprint)
}

/// The instructions one model call was given: the fingerprint of the whole text sent and the
/// files that went into it. Saved on the assistant message the call produced
/// ([`crate::message::Message::prompt_sources`]); for an outside agent's session (Claude Code),
/// on the first message of each segment, the instructions being sent once per segment.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct PromptSources {
    /// The git blob id ([`fingerprint`]) of the whole system prompt as sent: it changes with any
    /// part of it, the parts Papote writes from data included.
    pub fingerprint: String,
    /// The text files that went in, in the order they are written; never a file left out.
    pub sources: Vec<PromptSource>,
}

impl PromptSources {
    /// The record of a call sent `system`, made of `sources`.
    pub fn new(system: &str, sources: Vec<PromptSource>) -> Self {
        Self {
            fingerprint: fingerprint(system),
            sources,
        }
    }

    /// Every fingerprint the record names: the whole prompt's, then each file's. What a store
    /// keeps a text for ([`crate::prompt_texts`]).
    pub fn fingerprints(&self) -> impl Iterator<Item = &str> {
        std::iter::once(self.fingerprint.as_str())
            .chain(self.sources.iter().map(|s| s.fingerprint.as_str()))
    }
}

/// What part of the instructions a file is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum PromptSourceKind {
    /// Papote's rules for every agent (layer 1).
    Rules,
    /// How permissions work, for every agent of a workspace (layer 1).
    Permissions,
    /// The workspace's `.papote/instructions.md` (layer 3).
    WorkspaceInstructions,
    /// The agent's own file, or the workspace's override of it (layer 4).
    Agent,
}

impl PromptSourceKind {
    /// Its wire name, as the teacher's transcript writes it.
    pub fn name(self) -> &'static str {
        match self {
            Self::Rules => "rules",
            Self::Permissions => "permissions",
            Self::WorkspaceInstructions => "workspaceInstructions",
            Self::Agent => "agent",
        }
    }
}

/// One file that went into the instructions.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct PromptSource {
    /// What part it is.
    pub kind: PromptSourceKind,
    /// Where it comes from: shipped with Papote, a file of the workspace, or a plugin's.
    pub origin: AgentOrigin,
    /// Its path as the person knows it: from the top of Papote's repository for a shipped
    /// file (`crates/papote-core/src/rules.md`), from the workspace's folder for a workspace
    /// file (`.papote/agents/reviewer.md`), from the plugin's folder for a plugin's
    /// (`agents/engineer.md`).
    pub path: String,
    /// The git blob id ([`fingerprint`]) of the file's whole text as read.
    pub fingerprint: String,
}

impl PromptSource {
    /// A file shipped with Papote, `text` its whole content as compiled in.
    pub fn papote(kind: PromptSourceKind, path: &str, text: &str) -> Self {
        Self::of(kind, AgentOrigin::Papote, path, text)
    }

    /// A file of the workspace, `path` from its folder, `text` as read.
    pub fn workspace(kind: PromptSourceKind, path: &str, text: &str) -> Self {
        Self::of(kind, AgentOrigin::Workspace, path, text)
    }

    /// A file plugin `plugin` lends, `path` from its folder, `text` as read.
    pub fn plugin(kind: PromptSourceKind, plugin: &str, path: &str, text: &str) -> Self {
        let origin = AgentOrigin::Plugin {
            plugin: plugin.to_owned(),
        };
        Self::of(kind, origin, path, text)
    }

    fn of(kind: PromptSourceKind, origin: AgentOrigin, path: &str, text: &str) -> Self {
        Self {
            kind,
            origin,
            path: path.to_owned(),
            fingerprint: fingerprint(text),
        }
    }

    /// Where it comes from, in a few words: `Papote`, `workspace` or `plugin <id>`.
    pub fn origin_text(&self) -> String {
        match &self.origin {
            AgentOrigin::Papote => "Papote".to_owned(),
            AgentOrigin::Workspace => "workspace".to_owned(),
            AgentOrigin::Plugin { plugin } => format!("plugin {plugin}"),
        }
    }
}

/// The files that go into the instructions `layers` render, in their order: exactly those
/// [`Layers::render`] writes. `agent` is the file the agent's own text came from, named only
/// when that text is written (a missing agent's notice, or an unattended block alone, has no
/// file).
pub fn included(layers: &Layers, agent: Option<&PromptSource>) -> Vec<PromptSource> {
    let mut out = Vec::new();
    if !layers.rules.trim().is_empty() {
        out.push(rules_source(&layers.rules));
    }
    if let Some(ws) = &layers.workspace {
        if !ws.permissions.trim().is_empty() {
            out.push(PromptSource::papote(
                PromptSourceKind::Permissions,
                PERMISSIONS_SOURCE,
                PERMISSIONS_FILE,
            ));
        }
        // Named when some of it is written for the setup; its fingerprint is the whole file's.
        let written = |t: &str| {
            !crate::conditions::render_workspace(t, &layers.setup)
                .trim()
                .is_empty()
        };
        if let Some(text) = ws.instructions.as_deref().filter(|t| written(t)) {
            out.push(PromptSource::workspace(
                PromptSourceKind::WorkspaceInstructions,
                crate::learn::lesson::INSTRUCTIONS_FILE,
                text,
            ));
        }
    }
    let agent_written = layers
        .agent
        .as_deref()
        .is_some_and(|a| !a.trim().is_empty());
    if let (true, Some(source)) = (agent_written, agent) {
        out.push(source.clone());
    }
    out
}

/// The rules' entry: the shipped `rules.md`, fingerprinted whole, when `rules` is its text;
/// else the configured text itself, under [`CONFIGURED_RULES`].
fn rules_source(rules: &str) -> PromptSource {
    if rules.trim() == crate::agents::RULES {
        PromptSource::papote(
            PromptSourceKind::Rules,
            crate::agents::RULES_SOURCE,
            RULES_FILE,
        )
    } else {
        PromptSource::papote(PromptSourceKind::Rules, CONFIGURED_RULES, rules)
    }
}

#[cfg(test)]
#[path = "prompt_sources_tests.rs"]
mod tests;
