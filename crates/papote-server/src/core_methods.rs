//! The `conversation.*`, `card.*` and `settings.*` methods: thin calls into the engine.
//!
//! Turns run in their own task: `conversation.send` and `card.answer` return as soon as the
//! change is saved, and the turn's progress reaches the shell as patches. A turn goes on when
//! the connection that started it closes.

use crate::methods::App;
use crate::rpc::{
    CardAnswerParams, CardAnswerResult, ConversationChoicesParams, ConversationChooseParams,
    ConversationChooseResult, ConversationCreateParams, ConversationCreateResult,
    ConversationDeleteResult, ConversationEndParams, ConversationEndPlanParams,
    ConversationEndPlanResult, ConversationEndResult, ConversationIdParams, ConversationMoveParams,
    ConversationMoveResult, ConversationRestoreResult, ConversationSendParams,
    ConversationSendResult, ConversationSetStateParams, ConversationSetStateResult,
    ConversationStopParams, ConversationStopResult, RpcError, SettingsAgentFileParams,
    SettingsAgentFileResult, SettingsAgentsParams, SettingsAgentsResult,
    SettingsGeneralAgentDefaultParams, SettingsSetAgentDefaultParams,
    SettingsSetGeneralAgentDefaultParams, SettingsSetParams, parse_params, to_json,
};
use papote_core::agent_default::AgentDefault;
use papote_core::engine::Sent;
use papote_core::ids::{AttachmentId, ConversationId, RunId};
use serde_json::Value;
use std::time::Duration;

/// How long a title's model call may take before it is dropped (which cancels it at the
/// provider, or ends an outside agent's process).
const AUTO_TITLE_TIMEOUT: Duration = Duration::from_secs(90);

impl App {
    /// The `conversation.*` and `card.*` methods; `None` for another method.
    pub(crate) async fn call_conversation_method(
        &self,
        method: &str,
        params: Value,
    ) -> Option<Result<Value, RpcError>> {
        Some(match method {
            "conversation.create" => self.create(params).await,
            "conversation.choices" => self.choices(params).await,
            "conversation.choose" => self.choose(params).await,
            "conversation.move" => self.move_to(params).await,
            "conversation.send" => self.send(params).await,
            "conversation.stop" => self.stop(params).await,
            "conversation.setState" => self.set_state(params).await,
            "conversation.resume" => self.resume(params).await,
            "conversation.endPlan" => self.end_plan(params).await,
            "conversation.end" => self.end(params).await,
            "conversation.rename" => self.conversation_rename(params).await,
            "conversation.compact" => self.compact(params).await,
            "card.explain" => self.explain(params).await,
            "conversation.delete" => self.delete(params).await,
            "conversation.restore" => self.restore(params).await,
            "conversation.output" => self.conversation_output(params).await,
            "conversation.promptText" => self.prompt_text(params).await,
            "conversation.export" => self.export(params).await,
            "conversation.search" => self.search(params).await,
            "card.answer" => self.answer(params).await,
            "conversation.rate" | "conversation.unrate" => {
                return self.call_feedback_method(method, params).await;
            }
            "conversation.unqueue" | "conversation.sendQueued" => {
                return self.call_queue_method(method, params).await;
            }
            "conversation.tools" | "conversation.setTools" => {
                return self.call_tools_method(method, params).await;
            }
            "conversation.reject" | "conversation.setTags" | "conversation.setWorkPlace" => {
                return self.call_review_method(method, params).await;
            }
            _ => return self.call_learn_method(method, params).await,
        })
    }

    /// The `settings.*` methods; `None` for another method.
    pub(crate) async fn call_core_settings_method(
        &self,
        method: &str,
        params: Value,
    ) -> Option<Result<Value, RpcError>> {
        Some(match method {
            "settings.set" => self.settings_set_workspace(params).await,
            "settings.agents" => self.agents(params).await,
            "settings.setAgentDefault" => self.set_agent_default(params).await,
            "settings.generalAgentDefault" => self.general_agent_default(params).await,
            "settings.setGeneralAgentDefault" => self.set_general_agent_default(params).await,
            "settings.agentFile" => self.agent_file(params).await,
            _ => return self.call_levels_method(method, params).await,
        })
    }

    async fn create(&self, params: Value) -> Result<Value, RpcError> {
        let p: ConversationCreateParams = parse_params(params)?;
        let choice = p.choice.unwrap_or_default();
        if p.secret && p.preset.is_some() {
            return Err(RpcError::new(
                crate::rpc::codes::INVALID_PARAMS,
                "`secret` cannot be combined with a `preset`: a prepared conversation is saved \
                 with its title",
            ));
        }
        let conversation = match (&p.preset, &p.workspace) {
            (Some(id), Some(ws)) => {
                let (preset, _) = self.engine.prepared_preset(ws, id).await?;
                self.engine
                    .create_preset_conversation(ws, &choice, p.own_working_folder, &preset.title)
                    .await?
            }
            (Some(_), None) => {
                return Err(RpcError::new(
                    crate::rpc::codes::INVALID_PARAMS,
                    "`preset` needs a `workspace`: a prepared conversation belongs to one",
                ));
            }
            (None, ws) => {
                self.engine
                    .create_conversation_with_secret(
                        ws.as_ref(),
                        &choice,
                        p.own_working_folder,
                        p.secret,
                    )
                    .await?
            }
        };
        to_json(ConversationCreateResult { conversation })
    }

    async fn choose(&self, params: Value) -> Result<Value, RpcError> {
        let p: ConversationChooseParams = parse_params(params)?;
        let chosen = self.engine.choose_live(&p.conversation, &p.choice).await?;
        let effort_ignored = self.engine.effort_ignored(&chosen.conversation);
        to_json(ConversationChooseResult {
            conversation: chosen.conversation,
            effort_ignored,
            next_turn: chosen.next_turn,
        })
    }

    async fn move_to(&self, params: Value) -> Result<Value, RpcError> {
        let p: ConversationMoveParams = parse_params(params)?;
        let conversation = self
            .engine
            .move_conversation(&p.conversation, &p.workspace)
            .await?;
        to_json(ConversationMoveResult { conversation })
    }

    async fn send(&self, params: Value) -> Result<Value, RpcError> {
        let p: ConversationSendParams = parse_params(params)?;
        let attachments = p.attachments.unwrap_or_default();
        to_json(
            self.send_message(&p.conversation, &p.text, &attachments)
                .await?,
        )
    }

    /// The person's message `text` sent in `conversation`: a turn starts, or the message is
    /// queued while one runs. What `conversation.send` and `prepared.start` do.
    pub(crate) async fn send_message(
        &self,
        conversation: &ConversationId,
        text: &str,
        attachments: &[AttachmentId],
    ) -> Result<ConversationSendResult, RpcError> {
        let sent = self
            .engine
            .send_with(conversation, text, attachments)
            .await?;
        self.engine
            .record_message(conversation, matches!(sent, Sent::Queued(_)))
            .await;
        Ok(match sent {
            Sent::Turn(turn) => {
                self.spawn_turn(turn.clone());
                ConversationSendResult {
                    turn: Some(turn),
                    queued: None,
                }
            }
            Sent::Queued(message) => ConversationSendResult {
                turn: None,
                queued: Some(message),
            },
        })
    }

    async fn stop(&self, params: Value) -> Result<Value, RpcError> {
        let p: ConversationStopParams = parse_params(params)?;
        let stopped = self.engine.stop(&p.conversation).await?;
        // Messages queued during the turn: the next turn reads them. The loop that drove the
        // turn may have started it already; then there is nothing left to start here.
        if let Some(run) = &stopped {
            self.engine.record_stop(&p.conversation, run).await;
            match self.engine.continue_with_queued(&p.conversation, run).await {
                Ok(Some(next)) => self.spawn_turn(next),
                Ok(None) => {}
                Err(e) => eprintln!(
                    "papote-server: the messages queued during turn {run} could not start a \
                     turn: {e}"
                ),
            }
        }
        to_json(ConversationStopResult { stopped })
    }

    /// Resumes the turn an interrupted conversation was cut off in: **Resume** on its card.
    async fn resume(&self, params: Value) -> Result<Value, RpcError> {
        let p: crate::rpc::ConversationResumeParams = parse_params(params)?;
        let turn = self.engine.resume_interrupted(&p.conversation).await?;
        self.spawn_turn(turn);
        to_json(crate::rpc::ConversationResumeResult {})
    }

    async fn set_state(&self, params: Value) -> Result<Value, RpcError> {
        let p: ConversationSetStateParams = parse_params(params)?;
        let conversation = self.engine.set_state(&p.conversation, p.state).await?;
        self.engine.record_state(&conversation);
        to_json(ConversationSetStateResult { conversation })
    }

    /// What an end action of the folder's filler would do; changes nothing.
    async fn end_plan(&self, params: Value) -> Result<Value, RpcError> {
        let p: ConversationEndPlanParams = parse_params(params)?;
        let plan = match &p.card {
            Some(card) => {
                self.engine
                    .end_plan_through_card(&p.conversation, &p.action, card)
                    .await?
            }
            None => {
                self.engine
                    .end_plan(&p.conversation, &p.action, p.options.as_ref())
                    .await?
            }
        };
        to_json(ConversationEndPlanResult { plan })
    }

    /// Ends a conversation with an end action of its folder's filler: the filler first, then
    /// the conversation, or nothing changed. With `card`, answers that card instead and the
    /// conversation ends when its turn completes.
    async fn end(&self, params: Value) -> Result<Value, RpcError> {
        let p: ConversationEndParams = parse_params(params)?;
        if let Some(card) = &p.card {
            let (conversation, warnings) = self
                .engine
                .end_through_card(&p.conversation, &p.action, p.options.as_ref(), card)
                .await?;
            return to_json(ConversationEndResult {
                conversation,
                message: None,
                warnings,
                link: None,
            });
        }
        let (conversation, done) = self
            .engine
            .end_conversation(&p.conversation, &p.action, p.options.as_ref())
            .await?;
        to_json(ConversationEndResult {
            conversation,
            message: done.message,
            warnings: done.warnings,
            link: done.link,
        })
    }

    async fn compact(&self, params: Value) -> Result<Value, RpcError> {
        let p: crate::rpc::ConversationCompactParams = parse_params(params)?;
        let with = p.with.map(|w| papote_core::engine::Summariser {
            provider: w.provider,
            model: w.model,
        });
        let conversation = self.engine.compact(&p.conversation, with).await?;
        to_json(crate::rpc::ConversationCompactResult { conversation })
    }

    async fn explain(&self, params: Value) -> Result<Value, RpcError> {
        let p: crate::rpc::CardExplainParams = parse_params(params)?;
        let chars = p.card.chars().count();
        if p.card.trim().is_empty() || chars > crate::rpc::CARD_EXPLAIN_MAX_CHARS {
            return Err(RpcError::new(
                crate::rpc::codes::INVALID_PARAMS,
                format!(
                    "card must hold 1 to {} characters",
                    crate::rpc::CARD_EXPLAIN_MAX_CHARS
                ),
            ));
        }
        let text = self.engine.explain_card(&p.conversation, &p.card).await?;
        to_json(crate::rpc::CardExplainResult { text })
    }

    async fn delete(&self, params: Value) -> Result<Value, RpcError> {
        let p: ConversationIdParams = parse_params(params)?;
        // The engine tells its purge timer of the deletion ([`Self::schedule_purge`]).
        self.engine.delete(&p.conversation).await?;
        let undo_ms = self.engine.undo_window_ms();
        to_json(ConversationDeleteResult { undo_ms })
    }

    async fn restore(&self, params: Value) -> Result<Value, RpcError> {
        let p: ConversationIdParams = parse_params(params)?;
        let conversation = self.engine.restore(&p.conversation).await?;
        to_json(ConversationRestoreResult { conversation })
    }

    async fn export(&self, params: Value) -> Result<Value, RpcError> {
        let p: ConversationIdParams = parse_params(params)?;
        let document = self
            .engine
            .export_conversation(&p.conversation, crate::PAPOTE_VERSION)
            .await?;
        let suggested_file_name =
            papote_core::export::suggested_file_name(&document.conversation.title);
        to_json(crate::rpc::ConversationExportResult {
            document,
            suggested_file_name,
        })
    }

    /// The conversations of a workspace found by title or by message text. Reads only: it
    /// holds no conversation and waits on no turn.
    async fn search(&self, params: Value) -> Result<Value, RpcError> {
        let p: crate::rpc::ConversationSearchParams = parse_params(params)?;
        let found = self
            .engine
            .search_conversations(&p.workspace, &p.query, p.limit);
        to_json(found.await?)
    }

    /// The exact text a reply's instructions name by `fingerprint`, or `null`: not stored.
    async fn prompt_text(&self, params: Value) -> Result<Value, RpcError> {
        let p: crate::rpc::ConversationPromptTextParams = parse_params(params)?;
        let found = self.engine.prompt_text(&p.conversation, &p.fingerprint);
        to_json(crate::rpc::ConversationPromptTextResult { text: found.await? })
    }

    async fn answer(&self, params: Value) -> Result<Value, RpcError> {
        let p: CardAnswerParams = parse_params(params)?;
        let resumed = self.engine.answer_card(&p.card, &p.answer).await?;
        if let Some(turn) = &resumed {
            self.spawn_turn(turn.clone());
        }
        to_json(CardAnswerResult { resumed })
    }

    async fn settings_set_workspace(&self, params: Value) -> Result<Value, RpcError> {
        let p: SettingsSetParams = parse_params(params)?;
        if let Some(Some(folder)) = &p.settings.folder {
            crate::workspace_folder::check(folder).await?;
        }
        let settings = self.engine.set_settings(&p.workspace, &p.settings).await?;
        self.engine.record_settings(&p.workspace, &p.settings);
        let retention = &p.settings;
        if retention.activity_keep_days.is_some() || retention.activity_max_entries.is_some() {
            // The new retention applies now; the setting is saved even if this fails.
            if let Err(e) = self.activity_writer.prune(&p.workspace).await {
                eprintln!(
                    "papote-server: activity: pruning {} failed: {e}",
                    p.workspace
                );
            }
        }
        to_json(settings)
    }

    async fn choices(&self, params: Value) -> Result<Value, RpcError> {
        let p: ConversationChoicesParams = match params {
            Value::Null => ConversationChoicesParams::default(),
            params => parse_params(params)?,
        };
        to_json(self.engine.choice_options_in(p.workspace.as_ref()).await?)
    }

    async fn agents(&self, params: Value) -> Result<Value, RpcError> {
        let p: SettingsAgentsParams = parse_params(params)?;
        let agents = self.engine.agent_defaults(&p.workspace).await?;
        to_json(SettingsAgentsResult { agents })
    }

    async fn agent_file(&self, params: Value) -> Result<Value, RpcError> {
        let p: SettingsAgentFileParams = parse_params(params)?;
        let path = self.engine.agent_override(&p.workspace, &p.agent).await?;
        to_json(SettingsAgentFileResult { path })
    }

    async fn set_agent_default(&self, params: Value) -> Result<Value, RpcError> {
        let p: SettingsSetAgentDefaultParams = parse_params(params)?;
        let row = self
            .engine
            .set_agent_default(&p.workspace, &p.agent, p.default)
            .await?;
        to_json(row)
    }

    async fn general_agent_default(&self, params: Value) -> Result<Value, RpcError> {
        let p: SettingsGeneralAgentDefaultParams = parse_params(params)?;
        to_json(self.engine.general_agent_default(&p.workspace).await?)
    }

    async fn set_general_agent_default(&self, params: Value) -> Result<Value, RpcError> {
        let p: SettingsSetGeneralAgentDefaultParams = parse_params(params)?;
        let default = AgentDefault {
            provider: p.provider,
            model: p.model,
            effort: p.effort,
            approval_mode: p.approval_mode,
        };
        let view = self
            .engine
            .set_general_agent_default(&p.workspace, Some(default))
            .await?;
        to_json(view)
    }

    /// Purges, once `undo_ms` have passed, every deletion whose undo window is over. Called
    /// for every deletion the engine makes, whoever asked for it (the person's
    /// `conversation.delete` and `conversation.reject`, an agent's
    /// `papote.delete_conversation`), through its purge timer ([`crate::late_app`]). A deletion
    /// still pending when the server stops is purged at the next start
    /// ([`papote_core::engine::Engine::finish_deletions`]).
    pub(crate) fn schedule_purge(&self, undo_ms: i64) {
        let engine = self.engine.clone();
        // A few milliseconds more, so the window has passed by the engine's clock too.
        let wait = Duration::from_millis(u64::try_from(undo_ms).unwrap_or(0) + 50);
        tokio::spawn(async move {
            tokio::time::sleep(wait).await;
            if let Err(e) = engine.purge_due().await {
                eprintln!("papote-server: purging deleted conversations failed: {e}");
            }
        });
    }

    pub(crate) fn spawn_turn(&self, turn: RunId) {
        self.spawn_auto_title(turn.clone());
        let engine = self.engine.clone();
        tokio::spawn(async move {
            if let Err(e) = engine.drive(&turn).await {
                eprintln!("papote-server: turn {turn} stopped on an error: {e}");
            }
        });
    }

    /// Has a model write the title of the conversation `turn` starts, in a task of its own:
    /// the turn neither waits on it nor fails with it. Nothing is asked for a turn that gave
    /// no title or with the setting off ([`papote_core::engine::Engine::auto_title`]). A
    /// failure, or no answer within [`AUTO_TITLE_TIMEOUT`], is logged and the conversation
    /// keeps the title its first message gave.
    fn spawn_auto_title(&self, turn: RunId) {
        let engine = self.engine.clone();
        tokio::spawn(async move {
            match tokio::time::timeout(AUTO_TITLE_TIMEOUT, engine.auto_title(&turn)).await {
                Ok(Ok(_)) => {}
                Ok(Err(e)) => eprintln!(
                    "papote-server: no title written for the conversation of turn {turn}: {e}"
                ),
                Err(_) => eprintln!(
                    "papote-server: no title written for the conversation of turn {turn}: the \
                     model did not answer in time"
                ),
            }
        });
    }
}
