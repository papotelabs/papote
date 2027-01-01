//! The tools that control a conversation the caller started ([`super::start`]):
//! `papote.wait_conversation`, `papote.stop_conversation`, `papote.close_conversation`, and the
//! no-card paths of `papote.send_message` and `papote.read_conversation` to such a conversation.
//! Every one checks first that the target is the caller's own descendant: started by the
//! calling conversation, or by one it started ([`Engine::started_by`]).

use super::child_notice::started_parent;
use super::core_tools::{done, failed};
use super::drive::Run;
use super::last_reply::last_reply_text;
use super::signal::race;
use super::tools::ToolStep;
use super::{Engine, EngineError};
use crate::conversation::{Conversation, ConversationState};
use crate::ids::ConversationId;
use crate::start_tools::{
    CLOSE_CONVERSATION, STOP_CONVERSATION, WAIT_CONVERSATION, closed_text, not_started_by_you,
    parse_control, parse_wait, still_working, stopped_text, waited_text,
};
use serde_json::Value;
use std::future::{Future, poll_fn};
use std::pin::pin;
use std::task::Poll;

/// What ended one round of waiting.
enum Woke {
    /// The timeout passed.
    TimedOut,
    /// The conversation's loop let go, or may have started: look again.
    Changed,
}

/// How long a wait naps between two looks at a conversation no loop drives yet.
const NAP_MS: u64 = 250;

fn not_driven(id: &ConversationId) -> String {
    format!(
        "conversation {id} is working but nothing drives it here, and there is no timer to wait \
         on: read it with papote.read_conversation instead."
    )
}

impl Engine {
    /// The conversation `id` when it is a descendant of `run`'s: of the caller's workspace,
    /// not hidden, started by it or by one it started. The error is the call's result text,
    /// the same for any other id.
    pub(super) async fn started_target(
        &self,
        run: &Run,
        tool: &str,
        id: &ConversationId,
    ) -> Result<Conversation, String> {
        let no = || not_started_by_you(tool, id);
        let found = self
            .ports
            .store
            .conversation(id)
            .await
            .map_err(|e| e.to_string())?;
        let Some(target) = found.filter(|c| {
            c.workspace == run.conv.workspace && c.workspace.is_some() && c.automation.is_none()
        }) else {
            return Err(no());
        };
        match self.started_by(&run.conv.id, &target).await {
            Ok(true) => Ok(target),
            Ok(false) => Err(no()),
            Err(e) => Err(e.to_string()),
        }
    }

    /// `papote.wait_conversation`: returns when the conversation's turn ends, it waits on a
    /// card or it closes, or at the timeout; the person's Stop ends the wait, and the turn.
    pub(super) async fn wait_conversation_tool(&self, run: &Run, input: &Value) -> ToolStep {
        let (id, seconds) = match parse_wait(input) {
            Ok(parsed) => parsed,
            Err(e) => return failed(e),
        };
        // Registered before the target is read: the wait's result tells the change it reads, a
        // change saved after that is told once the wait is over ([`super::child_notice`]).
        let waiting = self.child_notes.begin_wait(&run.conv.id, &id);
        let step = self.wait_started(run, &id, seconds).await;
        self.finish_wait(waiting).await;
        step
    }

    async fn wait_started(&self, run: &Run, id: &ConversationId, seconds: u64) -> ToolStep {
        let id = id.clone();
        let target = match self.started_target(run, WAIT_CONVERSATION, &id).await {
            Ok(target) => target,
            Err(e) => return failed(e),
        };
        let mut timer = self
            .turn_starter
            .as_ref()
            .and_then(|s| s.sleep(seconds.saturating_mul(1000)));
        let mut conv = target;
        loop {
            match conv.state {
                ConversationState::Working => {}
                _ => return self.waited(&run.conv.id, &conv, false).await,
            }
            // The loop that drives the turn raises `ended` when it lets go; while none does
            // yet (the turn is saved, not driven), look again after a short nap. With no
            // timer to nap on, nothing drives the target and nothing would wake this wait.
            let driving = self.driving(&id).ok().flatten();
            let nap = match &driving {
                Some(_) => None,
                None => match self.turn_starter.as_ref().and_then(|s| s.sleep(NAP_MS)) {
                    Some(nap) => Some(nap),
                    None => return failed(not_driven(&id)),
                },
            };
            let mut changed = pin!(async {
                match (&driving, nap) {
                    (Some(signals), _) => signals.ended.wait().await,
                    (None, Some(nap)) => nap.await,
                    (None, None) => std::future::pending().await,
                }
            });
            let round = poll_fn(|cx| {
                if let Some(t) = timer.as_mut()
                    && t.as_mut().poll(cx).is_ready()
                {
                    return Poll::Ready(Woke::TimedOut);
                }
                changed.as_mut().poll(cx).map(|()| Woke::Changed)
            });
            match race(&run.signals.stop, round).await {
                None => return failed("stopped by the person"),
                Some(Woke::TimedOut) => return self.waited(&run.conv.id, &conv, true).await,
                Some(Woke::Changed) => {}
            }
            conv = match self.ports.store.conversation(&id).await {
                Ok(Some(c)) => c,
                Ok(None) => return failed(not_started_by_you(WAIT_CONVERSATION, &id)),
                Err(e) => return failed(e.to_string()),
            };
        }
    }

    /// The result of a wait on `conv`, read again now: its state and its last assistant message.
    async fn waited(
        &self,
        parent: &ConversationId,
        conv: &Conversation,
        timed_out: bool,
    ) -> ToolStep {
        let now = match self.ports.store.conversation(&conv.id).await {
            Ok(Some(c)) => c,
            Ok(None) => conv.clone(),
            Err(e) => return failed(e.to_string()),
        };
        let messages = match self.record_messages(&now.id).await {
            Ok(m) => m,
            Err(e) => return failed(e.to_string()),
        };
        let last = last_reply_text(&messages);
        // What this answer reports: a change to another state is told after the wait.
        self.child_notes.report(parent, &now.id, now.state);
        // Working after the timeout, whatever it was when the wait began.
        let timed_out = timed_out && now.state == ConversationState::Working;
        done(waited_text(
            &now.id,
            &crate::card_text::visible(&now.title),
            now.state,
            timed_out,
            last.as_deref(),
        ))
    }

    /// `papote.stop_conversation`: stops the turn running in the conversation, as the person's
    /// Stop does.
    pub(super) async fn stop_conversation_tool(&self, run: &Run, input: &Value) -> ToolStep {
        let id = match parse_control(input) {
            Ok(id) => id,
            Err(e) => return failed(e),
        };
        let target = match self.started_target(run, STOP_CONVERSATION, &id).await {
            Ok(target) => target,
            Err(e) => return failed(e),
        };
        let title = crate::card_text::visible(&target.title);
        match self.stop_by(&id, Some(&run.conv.id)).await {
            Ok(stopped) => done(stopped_text(&id, &title, stopped.is_some())),
            Err(EngineError::Busy) => failed(format!(
                "conversation {id} is busy with another action right now: call again."
            )),
            Err(e) => failed(e.to_string()),
        }
    }

    /// `papote.close_conversation`: ends the conversation once its turn is over, as
    /// `papote.close` does for the calling one.
    pub(super) async fn close_conversation_tool(&self, run: &Run, input: &Value) -> ToolStep {
        let id = match parse_control(input) {
            Ok(id) => id,
            Err(e) => return failed(e),
        };
        if let Err(e) = self.started_target(run, CLOSE_CONVERSATION, &id).await {
            return failed(e);
        }
        let _hold = match self.hold(&id) {
            Ok(hold) => hold,
            Err(EngineError::Busy) => return failed(still_working(&id)),
            Err(e) => return failed(e.to_string()),
        };
        let mut conv = match self.conversation(&id).await {
            Ok(conv) => conv,
            Err(e) => return failed(e.to_string()),
        };
        let title = crate::card_text::visible(&conv.title);
        match conv.state {
            ConversationState::Working
            | ConversationState::NeedsYou
            | ConversationState::Interrupted => {
                return failed(still_working(&id));
            }
            ConversationState::Ended => return done(closed_text(&id, &title)),
            ConversationState::YourTurn | ConversationState::Done => {}
        }
        // A secret child closed is dropped, with the ones it started.
        if conv.secret {
            return match self.drop_secret_held(&conv).await {
                Ok(()) => done(closed_text(&id, &title)),
                Err(e) => failed(e.to_string()),
            };
        }
        conv.state = ConversationState::Ended;
        conv.updated_at = self.ports.clock.now();
        // Its own child's close is its own act, told to nobody; a grandparent's is not.
        let _own = (started_parent(&conv) == Some(&run.conv.id))
            .then(|| self.child_notes.closing_own(&id));
        let saved = self
            .commit(crate::store::ChangeSet {
                conversations: vec![conv.clone()],
                ..Default::default()
            })
            .await;
        if let Err(e) = saved {
            return failed(e.to_string());
        }
        // Its folder may be removed while it is ended: a reopen asks `resolve` again.
        self.forget_folder(&id);
        self.publish_conversation(&conv);
        self.close_page(&id).await;
        done(closed_text(&id, &title))
    }
}
