//! What a session started with, kept so that a resumed session sends the same start of its
//! request and `claude` keeps its prompt cache.
//!
//! The tool definitions come first in a request, the system prompt second: a segment that
//! resumes a session with one tool more, or with instructions that name one plugin more, would
//! change both and lose the whole cache. So the session's first segment is remembered, in one
//! small file per session in the conversation's temporary folder ([`crate::tmp`]: removed at
//! the purge, swept at start), and a segment that resumes it is planned from it ([`plan`]):
//!
//! - the system prompt is the one the session started with, unchanged;
//! - the tools the first segment sent upfront stay upfront, in their first order; those it
//!   deferred (the agent's `upfrontTools` left them out, [`ToolSpec::deferred`]) and a tool
//!   added since are listed as deferred ([`crate::mcp`]): a definition is loaded by the model
//!   when it needs it (Claude Code's tool search), at the end of the conversation;
//! - instructions that differ from those last told are told as a note before the prompt
//!   ([`crate::kept_note`]), whose lines start with the session's tag: the system prompt a
//!   session starts with names the tag, so that a text that only looks like a note (a tool's
//!   output) is known for what it is.
//!
//! Deferring only moves where a definition is read. Every call still goes to the endpoint and
//! through the engine's gates, whatever the list said.
//!
//! The file is written once the segment has reached the model (its first step), so a segment
//! that failed or was stopped before tells its note again. A session under another agent (a
//! handoff: other instructions, so the cache is lost anyway), one whose file is missing or not
//! valid (or has no tag), and one that was compacted (the notes are gone from its context)
//! start over: with a new tag, and, when the session has a history, a first line in the prompt
//! that says its earlier notes no longer apply.

use crate::kept_note::{note, tag_rule, void};
use crate::mcp_list::DEFERRED_RULE;
use crate::random_hex;
use papote_core::outside::{SegmentRequest, SessionStart};
use papote_core::provider::ToolSpec;
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::io;
use std::path::{Path, PathBuf};

/// What a session started with.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Kept {
    /// The agent that runs it ([`SegmentRequest::agent`]).
    pub agent: String,
    /// The system prompt of its first segment, sent with every one since: the instructions,
    /// then the sentence that names the tag.
    pub system: String,
    /// Papote's instructions as last told: the first segment's, then what each note changed.
    pub told: String,
    /// The wire names of the tools its first segment sent upfront, in the order listed: not
    /// those it deferred ([`ToolSpec::deferred`]), which stay deferred. A file written before
    /// tools could be deferred from the start holds them all.
    pub first: Vec<String>,
    /// The session's secret: what starts the lines of a real note of changed instructions.
    /// Random for each session, written in no place a tool or a plugin reads but the system
    /// prompt (and so never logged); a file with none (an older one) is not resumed.
    #[serde(default)]
    pub tag: String,
}

/// How many random bytes a session's tag is made of (twice as many hex digits).
const TAG_BYTES: usize = 8;

/// A segment as it is sent.
#[derive(Debug)]
pub(crate) struct Plan {
    /// The request, with the system prompt, the prompt and the order of the tools that are
    /// sent.
    pub request: SegmentRequest,
    /// The wire names of the tools listed as deferred.
    pub deferred: HashSet<String>,
    /// What the session's file holds once the segment has reached the model; `None`: what it
    /// holds stands, or the segment keeps nothing.
    pub keep: Option<Kept>,
}

/// The segment of `request` that starts a session, or starts it over: the tools the engine
/// marked [`ToolSpec::deferred`] (the agent's `upfrontTools`) are listed deferred, after the
/// others, and the system prompt ends with [`DEFERRED_RULE`] when there is one; the rest are
/// the session's first tools, upfront. With tools, it gets a new tag (named in its system
/// prompt) and keeps what it sends; when it resumes a session (`resumed`), the notes in that
/// session's history no longer apply, and its prompt says so first. A segment with no tools (a
/// call beside the turns, which no segment resumes) is sent as it is, and keeps nothing.
fn start(mut request: SegmentRequest, resumed: bool) -> Plan {
    let mut keep = None;
    let (upfront, later): (Vec<ToolSpec>, Vec<ToolSpec>) = std::mem::take(&mut request.tools)
        .into_iter()
        .partition(|t| !t.deferred);
    let deferred: HashSet<String> = later.iter().map(|t| t.name.clone()).collect();
    let first: Vec<String> = upfront.iter().map(|t| t.name.clone()).collect();
    request.tools = upfront.into_iter().chain(later).collect();
    if !request.tools.is_empty() {
        let told = request.system.clone();
        if !deferred.is_empty() {
            request.system = format!("{told}\n\n{DEFERRED_RULE}");
        }
        let tag = random_hex(TAG_BYTES);
        match &tag {
            Some(tag) => {
                request.system = format!("{}\n\n{}", request.system, tag_rule(tag));
                keep = Some(Kept {
                    agent: request.agent.clone(),
                    system: request.system.clone(),
                    told,
                    first,
                    tag: tag.clone(),
                });
            }
            // Never a session whose note could be faked: it is sent without one, and the next
            // segment starts over.
            None => eprintln!(
                "papote-server: claude-code: no random bytes from the OS; a session keeps nothing"
            ),
        }
        if resumed {
            let void = void(tag.as_deref());
            request.prompt = match request.prompt.as_str() {
                "" => void,
                prompt => format!("{void}\n\n{prompt}"),
            };
        }
    }
    Plan {
        request,
        deferred,
        keep,
    }
}

/// Plans the segment of `request` from what its session's file held. A new session, no file
/// (or one that cannot be used: another agent, no tag), or a segment with no tools is a fresh
/// start ([`start`]): its own prompt, deferred what the engine marked. A session resumed from
/// its file keeps upfront the tools it started with ([`Kept::first`]) whatever they are marked
/// now, and defers every other: the start of its request stays the same. A file written before
/// tools could be deferred from the start lists every first tool, so they stay upfront.
pub(crate) fn plan(mut request: SegmentRequest, kept: Option<Kept>) -> Plan {
    let resumed = matches!(request.session, SessionStart::Resume(_)) && !request.tools.is_empty();
    let kept = kept.filter(|k| resumed && k.agent == request.agent && !k.tag.is_empty());
    let Some(kept) = kept else {
        let history = matches!(request.session, SessionStart::Resume(_));
        return start(request, history);
    };
    // The first tools in their first order, with today's definition; then the rest, deferred.
    // A tool of the first ones that is not offered now is not listed: it stays in the
    // session's history, which the model can no longer call it from.
    let (mut upfront, later): (Vec<ToolSpec>, Vec<ToolSpec>) = std::mem::take(&mut request.tools)
        .into_iter()
        .partition(|t| kept.first.contains(&t.name));
    let place = |tool: &ToolSpec| kept.first.iter().position(|name| *name == tool.name);
    upfront.sort_by_key(place);
    let deferred = later.iter().map(|t| t.name.clone()).collect();
    request.tools = upfront.into_iter().chain(later).collect();

    let now = std::mem::replace(&mut request.system, kept.system.clone());
    let keep = (now != kept.told).then(|| {
        if let Some(note) = note(&kept.tag, &kept.told, &now) {
            request.prompt = match request.prompt.as_str() {
                "" => note,
                prompt => format!("{note}\n\n{prompt}"),
            };
        }
        Kept { told: now, ..kept }
    });
    Plan {
        request,
        deferred,
        keep,
    }
}

/// The file of session `session` in its conversation's temporary folder `tmp`. `None` for an
/// id that is not a plain name of hex digits and `-` (a UUID, as Claude Code's are): nothing
/// is kept of such a session, never a file named from it.
pub(crate) fn file(tmp: &Path, session: &str) -> Option<PathBuf> {
    let plain = (1..=64).contains(&session.len())
        && session.bytes().all(|b| b.is_ascii_hexdigit() || b == b'-');
    plain.then(|| tmp.join(format!("papote-session-{session}.json")))
}

/// What `file` holds; `None` when there is none, or when it cannot be read or is not valid:
/// logged, and the session starts over.
async fn read(file: &Path) -> Option<Kept> {
    let said = match tokio::fs::read(file).await {
        Ok(bytes) => match serde_json::from_slice(&bytes) {
            Ok(kept) => return Some(kept),
            // Not the parser's words: they may quote the file.
            Err(_) => "is not valid".to_owned(),
        },
        Err(e) if e.kind() == io::ErrorKind::NotFound => return None,
        Err(e) => format!("was not read ({e})"),
    };
    eprintln!(
        "papote-server: claude-code: {} {said}; its session starts over",
        file.display()
    );
    None
}

/// Writes `kept` to `file`, whole or not at all: to a file beside it, then renamed.
async fn save(file: &Path, kept: &Kept) -> io::Result<()> {
    let bytes = serde_json::to_vec(kept).map_err(io::Error::other)?;
    let beside = file.with_extension("json.tmp");
    tokio::fs::write(&beside, bytes).await?;
    let renamed = tokio::fs::rename(&beside, file).await;
    if renamed.is_err() {
        let _ = tokio::fs::remove_file(&beside).await;
    }
    renamed
}

/// Forgets what `file` holds, so its session's next segment starts over; a file never written
/// is nothing to forget. One that cannot be removed is emptied instead, which reads as not
/// valid; a failure of both is logged.
async fn forget(file: &Path) {
    let removed = match tokio::fs::remove_file(file).await {
        Err(e) if e.kind() != io::ErrorKind::NotFound => Err(e),
        _ => Ok(()),
    };
    let Err(e) = removed else { return };
    if tokio::fs::write(file, b"").await.is_err() {
        eprintln!(
            "papote-server: claude-code: {} was not removed ({e}): its session may miss \
             instructions that changed",
            file.display()
        );
    }
}

/// Forgets what is kept of `session`, whose conversation's temporary folder is `tmp`: after a
/// compaction, which takes the notes out of the session's context.
pub(crate) async fn forget_session(tmp: &Path, session: &str) {
    if let Some(file) = file(tmp, session) {
        forget(&file).await;
    }
}

/// What a running segment does with its session's file, as its stream is read.
#[derive(Debug, Clone, Default)]
pub(crate) struct Keeper {
    /// The session's file; `None`: nothing is kept of this session.
    file: Option<PathBuf>,
    /// What to write there at the segment's first step.
    keep: Option<Kept>,
}

impl Keeper {
    /// A step started: the model has read this segment's system prompt and note, so the
    /// session's file says so from now on. Written at the first step only. A write that fails
    /// is logged, and costs the next segment the same note again.
    pub async fn reached_model(&mut self) {
        let (Some(file), Some(kept)) = (&self.file, self.keep.take()) else {
            return;
        };
        if let Err(e) = save(file, &kept).await {
            eprintln!(
                "papote-server: claude-code: {} was not written ({e})",
                file.display()
            );
        }
    }

    /// `claude` compacted the session by itself: the notes are gone from its context, so the
    /// file is forgotten, and not written by this segment any more.
    pub async fn compacted(&mut self) {
        self.keep = None;
        if let Some(file) = &self.file {
            forget(file).await;
        }
    }
}

/// What a segment's route holds of its plan ([`crate::mcp::Extras`]): what its list says and
/// what the reading of its stream keeps.
#[derive(Debug, Default)]
pub(crate) struct Offer {
    /// The segment has tools, so Claude Code's tool search is on: its `ToolSearch` is the one
    /// built-in tool allowed, and the list ends with the tool that is always deferred.
    pub search: bool,
    /// The wire names of the tools listed as deferred.
    pub deferred: HashSet<String>,
    /// The session's file, for the reading of the stream.
    pub keeper: Keeper,
}

/// The segment of `request` as it is sent, planned from what its session's file in `tmp`
/// holds, and what its route holds of that plan.
pub(crate) async fn planned(tmp: &Path, request: SegmentRequest) -> (SegmentRequest, Offer) {
    // A secret segment keeps no file: its system prompt and its id never reach the disk.
    let mut file = file(tmp, request.session.id());
    if request.secret {
        file = None;
    }
    // A new session has nothing kept: its file, if any, is of no use.
    let kept = match (&file, &request.session) {
        (Some(file), SessionStart::Resume(_)) => read(file).await,
        _ => None,
    };
    let Plan {
        request,
        deferred,
        keep,
    } = plan(request, kept);
    let offer = Offer {
        search: crate::command::searches(&request),
        deferred,
        keeper: Keeper { file, keep },
    };
    (request, offer)
}

#[cfg(test)]
#[path = "kept_defer_tests.rs"]
mod defer_tests;
#[cfg(test)]
#[path = "kept_tests.rs"]
mod tests;
