//! What a turn tells the person of a link whose tools it does not offer (wiki: External MCP
//! servers › The tool list, Statuses): one line in the conversation, naming the link by the
//! person's own name for it and carrying its id, so the shell can offer what the status needs
//! (**Sign in** for a link that needs it, the link's page for tools held back for review).

use super::id::LinkId;
use super::record::{Link, LinkTool};

/// Why a link on in the workspace, or some of its tools, is not offered in a turn.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LinkNoticeKind {
    /// Its last check failed: the server did not answer, or answered wrongly.
    NotAnswering,
    /// The server asked for a token the link has not got or cannot renew.
    NeedsSignIn,
    /// Some of its tools wait for the person to review them: added by the server, or changed
    /// since they were approved. The others are offered.
    HeldBack,
}

/// One line for the conversation about a link left out of a turn.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LinkNotice {
    /// The link it is about.
    pub link: LinkId,
    /// Why it is left out.
    pub kind: LinkNoticeKind,
    /// The line, in words for the person.
    pub text: String,
}

impl LinkNotice {
    /// *"<name> did not answer, so its tools are not offered in this turn"*.
    pub fn not_answering(link: &Link) -> Self {
        Self {
            link: link.id.clone(),
            kind: LinkNoticeKind::NotAnswering,
            text: format!(
                "{} did not answer, so its tools are not offered in this turn",
                link.name
            ),
        }
    }

    /// *"<name> needs you to sign in again; its tools are left out"*.
    pub fn needs_sign_in(link: &Link) -> Self {
        Self {
            link: link.id.clone(),
            kind: LinkNoticeKind::NeedsSignIn,
            text: format!(
                "{} needs you to sign in again; its tools are left out",
                link.name
            ),
        }
    }

    /// One line about tools of a connected `link` held back for the person's review (wiki:
    /// External MCP servers › The tool list, Review before use): one the server added, or one
    /// whose description or schema changed since the person approved it. One tool is named,
    /// as new or changed; several are counted. `held` is never empty.
    ///
    /// *"<name>'s tool <tool> is new and waits for your review, so it is not offered"*,
    /// *"<name>'s tool <tool> changed and waits for your review, so it is not offered"*,
    /// *"<name> has <n> tools waiting for your review, so they are not offered"*.
    pub fn held_back(link: &Link, held: &[&LinkTool]) -> Self {
        let text = match held {
            [tool] => format!(
                "{}'s tool {} {} and waits for your review, so it is not offered",
                link.name,
                tool.name,
                if tool.on { "changed" } else { "is new" }
            ),
            many => format!(
                "{} has {} tools waiting for your review, so they are not offered",
                link.name,
                many.len()
            ),
        };
        Self {
            link: link.id.clone(),
            kind: LinkNoticeKind::HeldBack,
            text,
        }
    }
}
