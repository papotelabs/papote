//! Who may do what with a session (wiki: Terminal plugin, The person's control; Decision 2).
//!
//! The rules are the core's and follow from three facts: whose the session is ([`Owner`]),
//! how far the person shared it with other conversations ([`Share`]), and whether the person
//! has taken it over ([`Session::take_over`]). The caller ([`Caller`]) is what the host learns
//! from the request, never the plugin's word. [`rule`] is the whole table, as a pure function;
//! the methods of [`Session`] here apply it to the session's present state.

use super::run::{Shared, State};
use super::{Owner, Session, SessionError};
use crate::emulator::TermSize;
use papote_core::ids::ConversationId;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::sync::Arc;
use std::time::{Duration, Instant};

/// How long after a write its writer is shown as typing ("Agent is typing").
pub const TYPING_SHOWN: Duration = Duration::from_secs(5);

/// How far a session is shared with the agents of conversations other than its owner's. Its
/// owner's conversation, and the person, need no share. It resets to `None` when the program
/// ends.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Share {
    /// Other conversations see it listed (name, profile, owner), never its output.
    #[default]
    None,
    /// They may read its output.
    Read,
    /// They may read it, type into it and resize it; never close it.
    ReadWrite,
}

impl Share {
    /// The share a new session starts with: the setting `shareNewSessions` (`none` or `read`,
    /// so never more than [`Share::Read`]) for the person's sessions; `None` for an agent's,
    /// whose own conversation needs no share.
    pub fn starting(owner: &Owner, share_new_sessions: Share) -> Share {
        match owner {
            Owner::Person => share_new_sessions.min(Share::Read),
            Owner::Agent { .. } => Share::None,
        }
    }
}

/// Who asks: the person (the Terminal tab, a view acting for them) or an agent, for its
/// conversation. The host fills it in from the request.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum Caller {
    /// The person.
    Person,
    /// An agent's tool call, acting for its conversation.
    Agent {
        /// The conversation it acts for.
        conversation: ConversationId,
    },
}

/// What a caller may do with a session, as `list_sessions` reports it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Access {
    /// Listed only.
    None,
    /// Read its output.
    Read,
    /// Read, type, resize.
    ReadWrite,
    /// Everything, close included: the person, or the conversation that created it.
    Owner,
}

/// What a caller asks to do.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Op {
    /// Read its output, its screen.
    Read,
    /// Type into it.
    Write,
    /// Set its size.
    Resize,
    /// End it.
    Close,
}

/// Why a caller may not do what it asked. The messages are for the agent that is refused.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum AccessError {
    /// Not shared with this conversation.
    #[error("the person has not shared this session with this conversation")]
    NotShared,
    /// Shared for reading only.
    #[error("the person has shared this session for reading only")]
    ReadOnly,
    /// The person has taken it over (`session-held`).
    #[error(
        "the person has taken over this session: wait until they release it; reading still works"
    )]
    Held,
    /// Only the conversation that created a session may close it.
    #[error("only the conversation that opened this session may close it")]
    NotOwner,
}

/// The whole table of The person's control: may `caller` do `op` to a session of `owner`,
/// shared as `share`, taken over by the person or not (`held`)?
pub fn rule(
    owner: &Owner,
    share: Share,
    held: bool,
    caller: &Caller,
    op: Op,
) -> Result<(), AccessError> {
    let own = match (caller, owner) {
        (Caller::Person, _) => return Ok(()),
        (Caller::Agent { conversation }, Owner::Agent { conversation: by }) => conversation == by,
        (Caller::Agent { .. }, Owner::Person) => false,
    };
    let granted = if own { Share::ReadWrite } else { share };
    match op {
        Op::Read if granted >= Share::Read => Ok(()),
        Op::Read => Err(AccessError::NotShared),
        Op::Write | Op::Resize | Op::Close if granted == Share::None => Err(AccessError::NotShared),
        Op::Write | Op::Resize if granted == Share::Read => Err(AccessError::ReadOnly),
        _ if held => Err(AccessError::Held),
        Op::Close if !own => Err(AccessError::NotOwner),
        _ => Ok(()),
    }
}

/// What `caller` may do with a session of `owner` shared as `share`, for `list_sessions`.
pub fn access(owner: &Owner, share: Share, caller: &Caller) -> Access {
    match (caller, owner) {
        (Caller::Person, _) => Access::Owner,
        (Caller::Agent { conversation }, Owner::Agent { conversation: by })
            if conversation == by =>
        {
            Access::Owner
        }
        _ => match share {
            Share::None => Access::None,
            Share::Read => Access::Read,
            Share::ReadWrite => Access::ReadWrite,
        },
    }
}

/// The session's control state, under the session's lock.
#[derive(Debug, Default)]
pub(crate) struct Rules {
    pub(crate) share: Share,
    /// Take-overs alive ([`TakeOver`]s not dropped).
    pub(crate) take_overs: usize,
    /// Writes by the person since the session began.
    person_writes: u64,
    /// For each conversation, `person_writes` when it was last told.
    told: HashMap<ConversationId, u64>,
    /// The last writer and when.
    last_write: Option<(Caller, Instant)>,
}

impl Rules {
    pub(crate) fn new(share: Share) -> Self {
        Self {
            share,
            ..Self::default()
        }
    }

    pub(crate) fn wrote(&mut self, caller: &Caller, at: Instant) {
        if *caller == Caller::Person {
            self.person_writes += 1;
        }
        self.last_write = Some((caller.clone(), at));
    }

    /// Whether the person typed since `conversation` was last told; tells it.
    pub(crate) fn take_person_typed(&mut self, conversation: &ConversationId) -> bool {
        let told = self.told.entry(conversation.clone()).or_insert(0);
        let typed = self.person_writes > *told;
        *told = self.person_writes;
        typed
    }

    pub(crate) fn typing(&self, now: Instant) -> Option<Caller> {
        let (caller, at) = self.last_write.as_ref()?;
        (now.saturating_duration_since(*at) < TYPING_SHOWN).then(|| caller.clone())
    }
}

/// The person's take-over of a session: while one is alive, agents' writes, resizes and closes
/// answer [`AccessError::Held`]. Dropping it releases the session. The server keeps one per
/// session with the plugin's views in the workspace, not with a connection (the host's
/// `Terminals`, wiki: Terminal plugin, Take over): it ends on `terminal.release`, the
/// session's close, the last view of the plugin in the workspace closing, or the plugin
/// leaving the workspace. Several may be alive; the session is held while any is.
#[must_use = "the take-over ends when this is dropped"]
pub struct TakeOver {
    shared: Arc<Shared>,
}

impl Drop for TakeOver {
    fn drop(&mut self) {
        let mut state = self.shared.lock();
        state.control.take_overs = state.control.take_overs.saturating_sub(1);
    }
}

impl std::fmt::Debug for TakeOver {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("TakeOver").finish_non_exhaustive()
    }
}

impl Session {
    /// How far it is shared with other conversations.
    pub fn share(&self) -> Share {
        self.shared().lock().control.share
    }

    /// Shares it as `share` (the person's choice in the tab's menu). Refused once the program
    /// has ended: the share resets then and a new one would grant nothing.
    pub fn set_share(&self, share: Share) -> Result<(), SessionError> {
        let mut state = self.shared().lock();
        if state.status != super::SessionState::Running {
            return Err(SessionError::Ended);
        }
        state.control.share = share;
        Ok(())
    }

    /// Whether the person has taken it over.
    pub fn held(&self) -> bool {
        self.shared().lock().control.take_overs > 0
    }

    /// Takes it over for the person, until the returned guard is dropped.
    pub fn take_over(&self) -> TakeOver {
        self.shared().lock().control.take_overs += 1;
        TakeOver {
            shared: Arc::clone(self.shared()),
        }
    }

    /// Whether `caller` may do `op` now.
    pub fn check(&self, caller: &Caller, op: Op) -> Result<(), AccessError> {
        self.check_in(&self.shared().lock(), caller, op)
    }

    /// [`Session::check`] against `state`, the session's state under a lock the caller holds,
    /// so that what it then does (a close's removal) cannot be overtaken by a take-over.
    pub(super) fn check_in(
        &self,
        state: &State,
        caller: &Caller,
        op: Op,
    ) -> Result<(), AccessError> {
        let control = &state.control;
        rule(
            self.owner(),
            control.share,
            control.take_overs > 0,
            caller,
            op,
        )
    }

    /// What `caller` may do now, for `list_sessions`.
    pub fn access(&self, caller: &Caller) -> Access {
        access(self.owner(), self.share(), caller)
    }

    /// Whether the person typed into it since `conversation`'s last call that asked
    /// (`personTyped`); asking resets it for that conversation. True on a conversation's first
    /// ask when the person has typed since the session began.
    pub fn person_typed(&self, conversation: &ConversationId) -> bool {
        self.shared().lock().control.take_person_typed(conversation)
    }

    /// Who typed into it in the last [`TYPING_SHOWN`], the last writer first: "Agent is
    /// typing" while it is an agent.
    pub fn typing(&self) -> Option<Caller> {
        self.shared().lock().control.typing(Instant::now())
    }

    /// Types `bytes` for `caller`, if the rules let it ([`Op::Write`]); records who typed. The
    /// rules are checked again once the input is this write's: a take-over made while it
    /// waited behind another write refuses it.
    pub async fn write_as(&self, caller: &Caller, bytes: &[u8]) -> Result<(), SessionError> {
        self.check(caller, Op::Write)?;
        self.write_if(bytes, || Ok(self.check(caller, Op::Write)?))
            .await?;
        self.shared().lock().control.wrote(caller, Instant::now());
        Ok(())
    }

    /// Resizes it for `caller`, if the rules let it ([`Op::Resize`]). As for a write, the
    /// rules are checked again when the resize's turn comes, so a take-over made while it
    /// was queued refuses it.
    pub async fn resize_as(&self, caller: &Caller, size: TermSize) -> Result<(), SessionError> {
        self.check(caller, Op::Resize)?;
        let (owner, caller, shared) = (
            self.owner().clone(),
            caller.clone(),
            Arc::clone(self.shared()),
        );
        let allowed = move || {
            let state = shared.lock();
            let control = &state.control;
            let held = control.take_overs > 0;
            Ok(rule(&owner, control.share, held, &caller, Op::Resize)?)
        };
        self.resize_if(size, Box::new(allowed)).await
    }
}

#[cfg(test)]
#[path = "access_tests.rs"]
mod tests;
