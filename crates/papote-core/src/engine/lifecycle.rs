//! The person's changes to a conversation's life: marking it done, ending it, reopening it,
//! and deleting it with Undo. An agent given `papote.set_conversation_state` or
//! `papote.delete_conversation` makes the same changes to another conversation of its
//! workspace, through the same functions and so by the same rules.
//!
//! **States.** The person sets `done`, `ended` or `your-turn` (reopen) with
//! [`Engine::set_state`]; never while a turn runs (`working`) or waits on a card
//! (`needs-you`): the person stops it first, else the waiting turn would go on in a closed
//! conversation as soon as its card is answered. An ended conversation is only reopened, not
//! marked done: Ended is the end of the lifecycle.
//!
//! **Deletion.** [`Engine::delete`] hides the conversation at once (the store's
//! `mark_deleted`: gone from every list and lookup, so every action on it is `not found`) and
//! publishes `null` at its key on `conversations` and its workspace's topic, and tells the sink
//! its own topic is gone ([`crate::view::EventSink::gone`]: the server drops the cached
//! snapshot, so a later `sub` loads from the store and is answered `not found`). For the undo
//! window ([`DEFAULT_UNDO_WINDOW_MS`]) [`Engine::restore`] brings it back whole. After it,
//! [`Engine::purge_due`] removes it for good; the engine never waits on time itself, so it
//! tells the server's [`PurgeTimer`] of each deletion, whoever made it (the person, a
//! rejection, an agent's `papote.delete_conversation`), and the server calls
//! [`Engine::purge_due`] when the window ends. At the next start [`Engine::finish_deletions`]
//! purges every deletion still pending, whatever its window: an Undo belongs to the run of
//! Papote it was offered in. A conversation started by another (`papote.call_agent` mode
//! `start`) has its parent told once its deletion is final, at the purge: a notice queued in the
//! parent, never a wake, and none when the parent deleted it itself; an Undo tells nothing
//! ([`super::child_deleted`]).
//!
//! **Working folder.** A conversation may have a folder of its own, made by the plugin filling
//! `conversation.workingFolder` ([`super::working_folder`]); a deletion does not touch it yet:
//! the delete flow (the filler's `remove`, `release`, **Finish first** / **Delete anyway** /
//! **Keep**) is a later part, and the purge must call the filler's `remove` first once built.
//! A conversation without one works in its workspace's folder, which a deletion never touches
//! (the slot's `Workspace --> [*]`).
//!
//! **Browser page.** The page a conversation's agent drove is closed when the conversation
//! ends (the person's **End**, or its agent's `papote.close`) and when it is
//! purged, rather than live on until the browser's idle stop ([`Engine::with_browser`]).

use super::child_notice::started_parent;
use super::{Engine, EngineError};
use crate::conversation::{Conversation, ConversationState, TurnStatus};
use crate::housekeeping::parse_title;
use crate::ids::ConversationId;
use crate::not_found::NotFoundReason;
use crate::path;
use crate::plugin::browser::{BrowserSource, PageOwner};
use crate::store::ChangeSet;
use crate::view::{PatchOp, Topic};
use std::sync::Arc;

/// How long a deletion may be undone, in milliseconds, unless the server sets another
/// ([`Engine::with_undo_window`]).
pub const DEFAULT_UNDO_WINDOW_MS: i64 = 10_000;

/// Told of every deletion the engine makes, so the purge that ends its undo window is never
/// left to whoever asked for the deletion: the server's waits the window, then calls
/// [`Engine::purge_due`] (the core has no timer of its own, and never spawns).
///
/// `deleted` must return at once: it is called while the deleted conversation is held.
pub trait PurgeTimer: Send + Sync {
    /// A conversation was just hidden; it may be undone for `undo_ms` milliseconds, after
    /// which it is to be purged.
    fn deleted(&self, undo_ms: i64);
}

impl Engine {
    /// Tells `timer` of every deletion ([`PurgeTimer`]). Without one, a deletion stays hidden
    /// until the caller runs [`Engine::purge_due`] itself, or the next start purges it
    /// ([`Engine::finish_deletions`]).
    pub fn with_purge_timer(mut self, timer: Arc<dyn PurgeTimer>) -> Self {
        self.purge_timer = Some(timer);
        self
    }

    /// Uses `browser` to close a conversation's page when the conversation ends or is purged
    /// (the plugin host answers `browser.*` on the same one). Without it nothing is closed: the
    /// browser's idle stop does.
    pub fn with_browser(mut self, browser: Arc<dyn BrowserSource>) -> Self {
        self.browser = browser;
        self
    }

    /// Sets how long a deletion may be undone, in milliseconds (at least 0).
    pub fn with_undo_window(mut self, ms: i64) -> Self {
        self.undo_window_ms = ms.max(0);
        self
    }

    /// How long a deletion may be undone, in milliseconds: the server's timer and the
    /// `conversation.delete` result.
    pub fn undo_window_ms(&self) -> i64 {
        self.undo_window_ms
    }

    /// Sets the state of conversation `id` to `target`, the person's choice: `done`, `ended`
    /// or `your-turn` (reopen). Setting the state it already has changes nothing. Holds the
    /// conversation like [`Engine::send`]. Errors: `Invalid` for `working` or `needs-you`
    /// (the engine's own); `Conflict` while a turn runs or waits on a card, and for marking an
    /// ended conversation done.
    pub async fn set_state(
        &self,
        id: &ConversationId,
        target: ConversationState,
    ) -> Result<Conversation, EngineError> {
        self.set_state_by(id, target, None).await
    }

    /// [`Engine::set_state`] made by the conversation `actor` (`papote.set_conversation_state`),
    /// or by the person (`None`). The direct parent ending a child it started is its own act,
    /// told to nobody ([`super::child_notice`]).
    pub(super) async fn set_state_by(
        &self,
        id: &ConversationId,
        target: ConversationState,
        actor: Option<&ConversationId>,
    ) -> Result<Conversation, EngineError> {
        self.refuse_hidden(id).await?;
        let _hold = self.hold(id)?;
        let mut conv = self.conversation(id).await?;
        check_change(conv.state, target)?;
        if conv.state == target {
            return Ok(conv);
        }
        // Closing a secret conversation drops it, with the ones started from it.
        if conv.secret && target == ConversationState::Ended {
            self.drop_secret_held(&conv).await?;
            conv.state = target;
            return Ok(conv);
        }
        conv.state = target;
        conv.updated_at = self.ports.clock.now();
        let _own = (actor.is_some() && started_parent(&conv) == actor)
            .then(|| self.child_notes.closing_own(id));
        self.commit(ChangeSet {
            conversations: vec![conv.clone()],
            ..Default::default()
        })
        .await?;
        self.publish_conversation(&conv);
        if target == ConversationState::Ended {
            // Its folder may be removed while it is ended: the first turn after a reopen asks
            // the filler as a session's first turn does, a failure included.
            self.forget_folder(id);
            self.end_page(&conv).await;
        }
        Ok(conv)
    }

    /// Closes the page conversation `id`'s agent drove, if any: the conversation was purged, or
    /// its turn was stopped. What it held of the person's tabs is revoked. A browser that does
    /// not run has nothing to close.
    pub(super) async fn close_page(&self, id: &ConversationId) {
        self.origins.tabs.end_conversation(id);
        self.browser
            .close(&PageOwner::Conversation(id.clone()))
            .await;
    }

    /// The conversation `conv` ended: its access to the person's tabs is revoked, and the page
    /// its agent drove, if any, stays open as one of the person's tabs of the conversation's
    /// workspace (closed for a conversation of none, which no Browser tab shows).
    pub(super) async fn end_page(&self, conv: &Conversation) {
        self.origins.tabs.end_conversation(&conv.id);
        self.browser
            .adopt(
                &PageOwner::Conversation(conv.id.clone()),
                conv.workspace.as_ref(),
            )
            .await;
    }

    /// Gives conversation `id` the title the person typed, by the rules of `papote.rename`
    /// ([`parse_title`]): trimmed, one line of 1 to 60 characters, not quoted, no final full
    /// stop. Works inside a workspace or outside any. The new header is published like any
    /// other change (`conversation`, `conversations`, and the workspace's topic). The same
    /// title changes nothing. Holds the conversation, waiting for a holder that is about to
    /// let go ([`Engine::hold_for_rename`]). Errors: `Invalid` for a refused title; `NotFound`
    /// for an unknown conversation; `Conflict` while a turn runs or waits on a card (its run
    /// would write the old title back), and for an automation's hidden run, which is read only.
    pub async fn rename_conversation(
        &self,
        id: &ConversationId,
        title: &str,
    ) -> Result<Conversation, EngineError> {
        let title = parse_title(&serde_json::json!({ "title": title }))
            .map_err(|e| EngineError::Invalid(e.trim_start_matches("invalid params: ").into()))?;
        // An automation's run keeps the title Papote wrote: it is read only.
        self.refuse_hidden(id).await?;
        let conflict = || {
            EngineError::Conflict(
                "a turn is running or waiting on a card; stop it before renaming the conversation"
                    .into(),
            )
        };
        let Some(_hold) = self.hold_for_rename(id).await? else {
            return Err(conflict());
        };
        let mut conv = self.conversation(id).await?;
        if matches!(
            conv.state,
            ConversationState::Working
                | ConversationState::NeedsYou
                | ConversationState::Interrupted
        ) {
            return Err(conflict());
        }
        if conv.title == title {
            return Ok(conv);
        }
        conv.title = title;
        conv.updated_at = self.ports.clock.now();
        self.commit(ChangeSet {
            conversations: vec![conv.clone()],
            ..Default::default()
        })
        .await?;
        self.publish_conversation(&conv);
        Ok(conv)
    }

    /// Holds conversation `id` for a rename. The loop that drove a turn publishes
    /// `your-turn` once it saved the turn's end, then still holds the conversation a moment
    /// (the bell, what was handed to it): the person may rename as soon as that shows, so the
    /// rename waits for the loop to let go rather than fail `Busy`, as it waits for a short
    /// action. `None` while the loop's turn has not ended (saved `working` or `needs-you`).
    pub(super) async fn hold_for_rename(
        &self,
        id: &ConversationId,
    ) -> Result<Option<super::hold::Hold<'_>>, EngineError> {
        loop {
            let signals = match self.hold_when_free(id, None).await {
                Ok(hold) => return Ok(Some(hold)),
                Err(Some(signals)) => signals,
                Err(None) => {
                    return Err(EngineError::Conflict(super::shutdown::STOPPING.into()));
                }
            };
            let conv = self.conversation(id).await?;
            if matches!(
                conv.state,
                ConversationState::Working
                    | ConversationState::NeedsYou
                    | ConversationState::Interrupted
            ) {
                return Ok(None);
            }
            signals.ended.wait().await;
        }
    }

    /// Deletes conversation `id`, undoable for [`Engine::undo_window_ms`]: hidden from now on,
    /// purged by [`Engine::purge_due`] once the window has passed, which the [`PurgeTimer`] is
    /// told of. `Conflict` while a turn
    /// runs; a conversation waiting on a card may be deleted (its turn goes with it).
    pub async fn delete(&self, id: &ConversationId) -> Result<(), EngineError> {
        self.delete_by(id, None).await
    }

    /// [`Engine::delete`] made by the conversation `actor` (`papote.delete_conversation`), or
    /// by the person (`None`). The direct parent deleting a child it started is its own act: its
    /// purge queues it no notice ([`super::child_deleted`]).
    pub(super) async fn delete_by(
        &self,
        id: &ConversationId,
        actor: Option<&ConversationId>,
    ) -> Result<(), EngineError> {
        let _hold = self.hold(id)?;
        let conv = self.conversation(id).await?;
        let own = actor.is_some() && started_parent(&conv) == actor;
        let deleted = self.delete_held(&conv).await;
        if own && deleted.is_ok() {
            self.child_notes.own_delete(id, true);
        }
        deleted
    }

    /// [`Engine::delete`] of `conv`, which the caller holds and read under that hold.
    pub(super) async fn delete_held(&self, conv: &Conversation) -> Result<(), EngineError> {
        if conv.state == ConversationState::Working {
            return Err(EngineError::Conflict(
                "a turn is running; stop it before deleting the conversation".into(),
            ));
        }
        // A secret conversation is dropped for good, with the ones started from it.
        if conv.secret {
            return self.drop_secret_held(conv).await;
        }
        // A plugin's change of its items, in flight, publishes them before the `null` below.
        let quiet = self.meta_quiet().await;
        self.ports
            .store
            .mark_deleted(&conv.id, self.ports.clock.now())
            .await?;
        self.publish_removed(conv);
        // The conversation's own topic has no value now: a sink that cached it drops it.
        self.ports.sink.gone(&Topic::Conversation(conv.id.clone()));
        drop(quiet);
        if let Some(timer) = &self.purge_timer {
            timer.deleted(self.undo_window_ms);
        }
        Ok(())
    }

    /// Undoes the deletion of conversation `id` within its window and returns it, published
    /// again as it was; for a prepared conversation the person rejected, the rejection too
    /// ([`Engine::undo_rejection`]). `NotFound` when it is not pending deletion (never deleted,
    /// unknown or already purged); `Conflict` when its window has passed.
    pub async fn restore(&self, id: &ConversationId) -> Result<Conversation, EngineError> {
        let _hold = self.hold(id)?;
        let pending = self.ports.store.deleted_conversations().await?;
        let Some(deleted) = pending.into_iter().find(|d| &d.conversation.id == id) else {
            return Err(EngineError::not_found(
                NotFoundReason::UnknownConversation,
                format!("deleted conversation {id}"),
            ));
        };
        if self.ports.clock.now().0 >= deleted.deleted_at.0 + self.undo_window_ms {
            return Err(EngineError::Conflict(
                "the deletion can no longer be undone".into(),
            ));
        }
        let conv = self.ports.store.unmark_deleted(id).await?.ok_or_else(|| {
            EngineError::not_found(
                NotFoundReason::UnknownConversation,
                format!("deleted conversation {id}"),
            )
        })?;
        // Back whole, as never deleted: a later deletion is judged anew.
        self.child_notes.own_delete(id, false);
        self.publish_conversation(&conv);
        self.undo_rejection(&conv).await?;
        Ok(conv)
    }

    /// Purges every deletion whose undo window has passed. Returns the conversations purged.
    /// One being restored at that moment is left for the next call.
    pub async fn purge_due(&self) -> Result<Vec<ConversationId>, EngineError> {
        let now = self.ports.clock.now().0;
        self.purge_where(|deleted_at| now >= deleted_at + self.undo_window_ms)
            .await
    }

    /// Purges every deletion still pending, whatever its window: call once at start, before
    /// [`Engine::recover`], so no deletion is left half-done by a stop. Returns how many.
    pub async fn finish_deletions(&self) -> Result<usize, EngineError> {
        Ok(self.purge_where(|_| true).await?.len())
    }

    async fn purge_where(
        &self,
        due: impl Fn(i64) -> bool,
    ) -> Result<Vec<ConversationId>, EngineError> {
        let mut purged = Vec::new();
        for deleted in self.ports.store.deleted_conversations().await? {
            let conv = deleted.conversation;
            let id = conv.id.clone();
            if !due(deleted.deleted_at.0) {
                continue;
            }
            let Ok(_hold) = self.hold(&id) else {
                continue;
            };
            // A turn still open (deleted while waiting on a card) never reaches its end, which
            // drops what **Allow once** lent it: dropped here.
            let open: Vec<_> = self
                .ports
                .store
                .turns(&id)
                .await?
                .into_iter()
                .filter(|t| matches!(t.status, TurnStatus::Running | TurnStatus::Waiting))
                .collect();
            // Read while it is still there; told once it is gone for good.
            let notice = self.deletion_notice(&conv).await;
            self.ports.store.purge_conversation(&id).await?;
            for turn in &open {
                self.turn_over(&turn.id);
            }
            self.forget(&id);
            self.close_page(&id).await;
            self.tell_outside_agents(&id).await;
            self.tell_deleted(&conv, notice).await;
            purged.push(id);
        }
        Ok(purged)
    }

    /// Has every outside agent remove its own files of the purged conversation `id`.
    pub(super) async fn tell_outside_agents(&self, id: &ConversationId) {
        let providers = self.ports.providers.current();
        for provider in providers.iter() {
            if let Some(agent) = provider.outside() {
                agent.forget_conversation(id).await;
            }
        }
    }

    /// Drops what the engine keeps in memory for a purged conversation: its notices, a title
    /// still to be written, the hosts
    /// lent to its page, whether its working folder is known, the programs never-ask lent it,
    /// the notes for its next step and any plugin's question still held on one of its cards.
    /// (What **Allow once** lent its turns went when each turn ended, or at the purge for a turn
    /// left open.)
    pub(super) fn forget(&self, id: &ConversationId) {
        self.notified
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .remove(id);
        self.forget_title_jobs(id);
        self.started.forget(id);
        self.child_notes.forget(id);
        self.origins.forget(id);
        self.folders_known
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .remove(id);
        let held: Vec<_> = {
            let mut permits = self.permits();
            permits.forget_conversation(id);
            permits.notes.remove(id);
            permits.notes_in_flight.remove(id);
            let cards: Vec<_> = permits
                .waiting
                .iter()
                .filter(|(_, q)| &q.ask.conversation == id)
                .map(|(card, _)| card.clone())
                .collect();
            cards
                .iter()
                .filter_map(|card| permits.waiting.remove(card))
                .collect()
        };
        // Dropped once the lock is released: a dropped question wakes its runner.
        drop(held);
    }

    /// Publishes `null` at `conv`'s key on `conversations` and its workspace's topic: it
    /// leaves the lists (the snapshots' entries are `Conversation | null` for this).
    pub(super) fn publish_removed(&self, conv: &Conversation) {
        let gone: Option<&Conversation> = None;
        let op = || PatchOp::set(path!["conversations", conv.id.to_string()], &gone);
        self.ports.sink.publish(&Topic::Conversations, vec![op()]);
        if let Some(slug) = &conv.workspace {
            self.ports
                .sink
                .publish(&Topic::Workspace(slug.clone()), vec![op()]);
        }
    }
}

/// Whether the person may move a conversation from `from` to `to`.
fn check_change(from: ConversationState, to: ConversationState) -> Result<(), EngineError> {
    use ConversationState::{Done, Ended, Interrupted, NeedsYou, Working, YourTurn};
    match (from, to) {
        (_, Working | NeedsYou | Interrupted) => Err(EngineError::Invalid(
            "only your-turn, done or ended can be set".into(),
        )),
        (Working, _) => Err(EngineError::Conflict(
            "a turn is running; stop it first".into(),
        )),
        (NeedsYou | Interrupted, _) => Err(EngineError::Conflict(
            "a card waits for an answer; answer it or stop the turn first".into(),
        )),
        (Ended, Done) => Err(EngineError::Conflict(
            "an ended conversation is reopened, not marked done".into(),
        )),
        (YourTurn | Done | Ended, YourTurn | Done | Ended) => Ok(()),
    }
}
