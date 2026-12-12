//! When a tool call began to run: stamped once on its block, saved and published before the
//! call runs, so a view times a running call from the same moment across a reload.

use super::drive::Run;
use super::{Engine, EngineError};
use crate::ids::ToolCallId;
use crate::message::Block;
use crate::path;
use crate::store::ChangeSet;
use crate::view::{PatchOp, Topic};

impl Engine {
    /// Stamps `startedAt` on call `id` in the run's history, unless it has one: a call shown
    /// on a card keeps the time it was first run, and an outside agent's call the time it
    /// arrived. The answer holding it is saved again and the block published (`set` at
    /// `["messages", id, "blocks", i]`). Nothing when the call is not in the history.
    pub(super) async fn mark_call_started(
        &self,
        run: &mut Run,
        id: &ToolCallId,
    ) -> Result<(), EngineError> {
        let found = run.history.iter().enumerate().rev().find_map(|(m, msg)| {
            msg.blocks
                .iter()
                .position(|b| matches!(b, Block::ToolCall { id: c, .. } if c == id))
                .map(|b| (m, b))
        });
        let Some((m, b)) = found else {
            return Ok(());
        };
        let now = self.ports.clock.now();
        let msg = &mut run.history[m];
        match &mut msg.blocks[b] {
            Block::ToolCall { started_at, .. } if started_at.is_none() => {
                *started_at = Some(now);
            }
            _ => return Ok(()),
        }
        let msg = msg.clone();
        self.commit(ChangeSet {
            messages: vec![msg.clone()],
            ..Default::default()
        })
        .await?;
        let op = PatchOp::set(
            path!["messages", msg.id.to_string(), "blocks", b],
            &msg.blocks[b],
        );
        self.ports
            .sink
            .publish(&Topic::Conversation(msg.conversation_id.clone()), vec![op]);
        Ok(())
    }
}
