//! The person's side of a conversation's tools (wiki: Conversations and agents › Tools of a
//! conversation): `conversation.tools` lists what the conversation has and what it could be
//! given, `conversation.setTools` adds or removes tools, for the conversation or also in the
//! agent's file. The person's click is not judged by the approval level; it is refused only
//! where the level denies calls of the tool (it would be added dead).
//!
//! **While a turn runs** the loop owns the conversation's record, so a change is handed to it
//! ([`RunSignals::change_tools`]): its next tool list and call check read it, its next save
//! keeps it ([`super::run::Run::sync_tools`]), and what is left when it is done saving is saved
//! by [`Engine::settle_tools`]. **Otherwise** the change is saved here, the conversation held.

use super::signal::RunSignals;
use super::{Engine, EngineError};
use crate::agent_file::{ALWAYS_PRESENT, AgentOrigin, FileEdit, edit_tools};
use crate::choice::ASSISTANT;
use crate::conversation::{Conversation, ConversationState};
use crate::conversation_tools::{
    ConversationTools, LiveTools, ToolAction, ToolChange, ToolChanger, ToolEntry, ToolOrigin,
    ToolScope, ToolsApply,
};
use crate::ids::{ConversationId, WorkspaceSlug};
use crate::permission_items::State;
use crate::request_tool::NOT_REQUESTABLE;
use crate::store::ChangeSet;
use crate::tool_bound::awaits_the_persons_send;
use crate::tools::{dotted_name, offered_to};

impl Engine {
    /// `conversation.tools`: the tools conversation `id` has now and those of its workspace it
    /// lacks, with their sizes, what its level does with a call, and its changes.
    pub async fn conversation_tools(
        &self,
        id: &ConversationId,
    ) -> Result<ConversationTools, EngineError> {
        Ok(self.tools_now(id).await?.1)
    }

    /// `conversation.setTools`: adds `add` and removes `remove` from conversation `id`, from its
    /// next step; with `file`, writes them into its agent's file too (a workspace's own agent,
    /// or the Assistant's override). The list after.
    ///
    /// # Errors
    /// [`EngineError::Ended`] for an ended conversation; [`EngineError::Invalid`] outside a
    /// workspace, for a name that is no tool of the workspace, one the level denies calls of,
    /// `ask`/`confirm`/`notify` to remove, a name both added and removed, and `file` where the
    /// agent's file cannot be written.
    pub async fn set_conversation_tools(
        &self,
        id: &ConversationId,
        add: &[String],
        remove: &[String],
        file: bool,
    ) -> Result<ConversationTools, EngineError> {
        let (conv, before) = self.tools_now(id).await?;
        if conv.state == ConversationState::Ended {
            return Err(EngineError::Ended);
        }
        let Some(slug) = conv.workspace.clone() else {
            return Err(EngineError::Invalid(
                "a conversation outside any workspace keeps the tools it has".into(),
            ));
        };
        let edits = self.checked_edits(&conv, &before, add, remove, file)?;
        if file {
            if !before.file_writable {
                return Err(EngineError::Invalid(format!(
                    "the file of {} cannot be changed here: only a workspace's own agent and \
                     the Assistant's override can",
                    conv.agent
                )));
            }
            self.write_agent_file(&slug, &conv.agent, &edits).await?;
        }
        let now = self.ports.clock.now();
        let changes: Vec<ToolChange> = edits
            .into_iter()
            .map(|(tool, edit)| ToolChange {
                tool,
                action: match edit {
                    FileEdit::Add => ToolAction::Add,
                    FileEdit::Remove => ToolAction::Remove,
                },
                by: ToolChanger::Person,
                agent: None,
                tool_call: None,
                turn: None,
                reason: None,
                in_file: file,
                scope: ToolScope::Conversation,
                at: now,
            })
            .collect();
        if changes.is_empty() {
            return Ok(before);
        }
        self.hand_tool_changes(id, &changes).await?;
        Ok(self.tools_now(id).await?.1)
    }

    /// Conversation `id` and its tools as they stand now: its record with the person's changes
    /// handed to the loop driving a turn there and not saved yet, so a change made while a turn
    /// runs is seen by the next one (removing a tool just added, before the loop saves it).
    async fn tools_now(
        &self,
        id: &ConversationId,
    ) -> Result<(Conversation, ConversationTools), EngineError> {
        // Read before the record: a change the loop saves in between is then in both, and
        // left out of the pending ones below. A short action's hold has none pending.
        let pending = match self.driving(id) {
            Ok(Some(signals)) => signals.pending_tools(),
            Ok(None) | Err(_) => Vec::new(),
        };
        let conv = self.conversation(id).await?;
        let pending: Vec<ToolChange> = pending
            .into_iter()
            .filter(|c| !conv.tool_changes.contains(c))
            .collect();
        let view = self.tools_view(&conv, &pending).await?;
        Ok((conv, view))
    }

    /// The changes `add` and `remove` ask for, each checked against `view` (the list before):
    /// a tool of the workspace, one the level does not deny calls of, never one of the three
    /// always present. A tool the conversation already has as asked is left out, unless `file`
    /// asks for the agent's file to change too.
    fn checked_edits(
        &self,
        conv: &Conversation,
        view: &ConversationTools,
        add: &[String],
        remove: &[String],
        file: bool,
    ) -> Result<Vec<(String, FileEdit)>, EngineError> {
        let find = |name: &String| {
            let name = dotted_name(name.trim());
            view.offered
                .iter()
                .map(|e| (e, true))
                .chain(view.not_offered.iter().map(|e| (e, false)))
                .find(|(e, _)| e.name == name)
                .ok_or_else(|| EngineError::Invalid(format!("{name} is no tool of this workspace")))
        };
        let mut edits = Vec::new();
        for name in add {
            let (entry, offered) = find(name)?;
            if remove.iter().any(|r| dotted_name(r.trim()) == entry.name) {
                return Err(EngineError::Invalid(format!(
                    "{} is both added and removed",
                    entry.name
                )));
            }
            if entry.call == State::Deny {
                return Err(EngineError::Invalid(format!(
                    "denied by {}: change the level to add {}",
                    conv.approval_mode, entry.name
                )));
            }
            if !offered || (file && !entry.in_file) {
                edits.push((entry.name.clone(), FileEdit::Add));
            }
        }
        for name in remove {
            let (entry, offered) = find(name)?;
            if ALWAYS_PRESENT.contains(&entry.name.as_str()) {
                return Err(EngineError::Invalid(format!(
                    "{} is always present: it cannot be removed",
                    entry.name
                )));
            }
            if offered || (file && entry.in_file) {
                edits.push((entry.name.clone(), FileEdit::Remove));
            }
        }
        Ok(edits)
    }

    /// Writes `edits` (each a tool into or out of it) into agent `agent`'s file in `slug`: a
    /// workspace agent's own file, or the Assistant's override (made from its shipped file when
    /// missing). All or none: every edit is made on the text first, which is written once, so
    /// an edit refused (a tool a glob denies) leaves the file as it was.
    async fn write_agent_file(
        &self,
        slug: &WorkspaceSlug,
        agent: &str,
        edits: &[(String, FileEdit)],
    ) -> Result<(), EngineError> {
        if edits.is_empty() {
            return Ok(());
        }
        let folder = self.workspace(slug).await?.folder.ok_or_else(|| {
            EngineError::Invalid(format!("workspace {slug} has no folder for agent files"))
        })?;
        let path = self.agent_override(slug, agent).await?;
        let invalid = |e: String| EngineError::Invalid(format!("{path}: {e}"));
        let text = self
            .agent_files
            .read_text(&folder, &path)
            .await
            .map_err(invalid)?
            .ok_or_else(|| invalid("not found".into()))?;
        let mut next: Option<String> = None;
        for (tool, edit) in edits {
            let current = next.as_deref().unwrap_or(text.as_str());
            if let Some(edited) = edit_tools(current, tool, *edit).map_err(invalid)? {
                next = Some(edited);
            }
        }
        if let Some(next) = next {
            self.agent_files
                .write_text(&folder, &path, &next)
                .await
                .map_err(invalid)?;
            self.expect_written(&folder, &path, &next);
        }
        Ok(())
    }

    /// Saves `changes` on conversation `id`, or hands them to the loop that drives a turn
    /// there.
    async fn hand_tool_changes(
        &self,
        id: &ConversationId,
        changes: &[ToolChange],
    ) -> Result<(), EngineError> {
        loop {
            let signals = match self.hold_when_free(id, None).await {
                Ok(_hold) => {
                    let mut conv = self.conversation(id).await?;
                    conv.tool_changes.extend(changes.iter().cloned());
                    conv.updated_at = self.ports.clock.now();
                    self.commit(ChangeSet {
                        conversations: vec![conv.clone()],
                        ..Default::default()
                    })
                    .await?;
                    self.publish_conversation(&conv);
                    return Ok(());
                }
                Err(Some(signals)) => signals,
                Err(None) => return Err(EngineError::Busy),
            };
            if signals.change_tools(changes.to_vec()) {
                return Ok(());
            }
            // The loop is done saving: once it let go, the conversation is held here.
            signals.ended.wait().await;
        }
    }

    /// Called by the loop, still holding the conversation, once it is done saving: closes the
    /// slot and saves the person's tool changes its saves did not carry.
    pub(super) async fn settle_tools(
        &self,
        signals: &RunSignals,
        id: &ConversationId,
    ) -> Result<(), EngineError> {
        let changes = signals.close_tools();
        if changes.is_empty() {
            return Ok(());
        }
        // Gone: deleted meanwhile.
        let Some(mut conv) = self.ports.store.conversation(id).await? else {
            return Ok(());
        };
        conv.tool_changes.extend(changes);
        conv.updated_at = self.ports.clock.now();
        self.commit(ChangeSet {
            conversations: vec![conv.clone()],
            ..Default::default()
        })
        .await?;
        self.publish_conversation(&conv);
        Ok(())
    }

    /// The tools of `conv` with `pending` changes (handed to its loop, not saved yet) applied,
    /// for its own agent.
    async fn tools_view(
        &self,
        conv: &Conversation,
        pending: &[ToolChange],
    ) -> Result<ConversationTools, EngineError> {
        let slug = conv.workspace.as_ref();
        // Within the bound the conversation records, as its turns are: a tool withheld by it
        // is listed as not offered, and `boundBy` says by whom. A prepared task the person has
        // not sent yet shows what it will have once they send it: no bound, so a tool its
        // preparer lacked can be reviewed and removed too.
        let unbound;
        let bounded = if awaits_the_persons_send(conv) {
            unbound = Conversation {
                tool_bound: Vec::new(),
                ..conv.clone()
            };
            &unbound
        } else {
            conv
        };
        let agent = self.conversation_agent(slug, bounded, &conv.agent).await?;
        let here = self.level_for(slug, &conv.approval_mode).await;
        let sizes = self.risk_sizes().await;
        let links = match slug {
            Some(ws) => Some(self.links_now(ws).await),
            None => None,
        };
        let changes: Vec<ToolChange> = conv.tool_changes.iter().chain(pending).cloned().collect();
        let live = LiveTools::of(&changes, None, false);
        let filter = agent.effective(&live);
        let mut offered = Vec::new();
        let mut not_offered = Vec::new();
        let mut tools = self.tools_in(conv, &conv.agent, links.as_ref()).await;
        tools.sort_by(|a, b| a.name.cmp(&b.name));
        tools.dedup_by(|a, b| a.name == b.name);
        for spec in tools {
            let name = dotted_name(&spec.name);
            let standing = self.tool_standing(
                (&here.level, &here.always_deny),
                &sizes,
                links.as_ref(),
                &name,
            );
            let in_file = offered_to(&agent.own, &name);
            // The conversation's own: a called agent's add for its turn says nothing of why
            // the conversation has the tool.
            let change = changes
                .iter()
                .rev()
                .find(|c| c.tool == name && c.scope == ToolScope::Conversation)
                .cloned();
            let is_offered = offered_to(&filter, &name);
            let origin = is_offered.then(|| {
                if ALWAYS_PRESENT.contains(&name.as_str()) {
                    ToolOrigin::Always
                } else if live.added.contains(&name) {
                    ToolOrigin::Added
                } else {
                    ToolOrigin::File
                }
            });
            let entry = ToolEntry {
                name: name.clone(),
                description: spec.description,
                size: standing.size,
                call: standing.call,
                origin,
                in_file,
                change,
            };
            if is_offered {
                offered.push(entry);
            } else if slug.is_some() && !NOT_REQUESTABLE.contains(&name.as_str()) {
                not_offered.push(entry);
            }
        }
        let outside = self
            .ports
            .providers
            .get(&conv.provider)
            .is_some_and(|p| p.outside().is_some());
        Ok(ConversationTools {
            agent: conv.agent.clone(),
            file_writable: self.file_writable(slug, &conv.agent).await,
            applies: if outside {
                ToolsApply::NextMessage
            } else {
                ToolsApply::NextStep
            },
            offered,
            not_offered,
            changes,
            bound_by: bounded.tool_bound.iter().map(|b| b.agent.clone()).collect(),
        })
    }

    /// Whether **Also in the agent's file** is offered for `agent` in `slug`: a workspace's own
    /// agent file that loads, or the Assistant (its override); never a plugin's lent agent nor
    /// another of Papote's own.
    async fn file_writable(&self, slug: Option<&WorkspaceSlug>, agent: &str) -> bool {
        let Some(slug) = slug else { return false };
        let has_folder = self
            .workspace(slug)
            .await
            .is_ok_and(|ws| ws.folder.is_some());
        if !has_folder {
            return false;
        }
        if agent == ASSISTANT {
            return true;
        }
        matches!(
            self.loaded_agent(slug, agent).await,
            Ok(Some(a)) if a.entry.origin == AgentOrigin::Workspace
        )
    }
}
