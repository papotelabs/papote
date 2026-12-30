//! `prepared.render` and `prepared.start`: a preset rendered by the core for a start, and a
//! conversation made from it whose first message is the rendered text.
//!
//! Both take the same params. `prepared.render` sends nothing: it answers the text, or the
//! template's line and message (a `status` of `rendered` or `failed`), so the Start dialog's
//! preview, Test start and Start give the same text. `prepared.start` renders, creates the
//! conversation with the preset's setup (never an approval level; what the workspace lacks is
//! left to its defaults) and sends the text as its first message. Codes: `-32602` for a request
//! that is wrong, an input value that does not fit, or (for `prepared.start`) a template that
//! fails, its line and message in the text; `-32001` for an unknown workspace.

use crate::methods::App;
use crate::rpc::{RpcError, codes, parse_params, to_json};
use papote_core::choice::ChoicePatch;
use papote_core::ids::{ConversationId, WorkspaceSlug};
use papote_core::prepared_run::{EnvUse, RunError, RunRequest, render_preset};
use papote_core::presets::PresetId;
use papote_core::presets::merge::{PreparedPreset, SetupField};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeMap;
use ts_rs::TS;

/// `prepared.render` and `prepared.start` params.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[ts(export)]
pub struct PreparedRunParams {
    /// The workspace.
    pub workspace: WorkspaceSlug,
    /// The preset (`own.<n>` or `<plugin>.<entry>`).
    pub preset: PresetId,
    /// The place it is started from: one of the preset's `places`.
    pub place: String,
    /// The facts the place gives (`message`, `path`…); `workspace` and `plugin` are added when
    /// left out.
    #[serde(default)]
    #[ts(optional, as = "Option<BTreeMap<String, String>>")]
    pub facts: BTreeMap<String, String>,
    /// The values of the declared inputs, by name: a string (text, multi-line, choice), a
    /// boolean (yes/no) or a list of strings. A left-out input takes its default, else is empty.
    #[serde(default)]
    #[ts(type = "Record<string, unknown>", optional)]
    pub inputs: BTreeMap<String, Value>,
    /// `papote.selection`: the text selected in the open tab when started.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub selection: Option<String>,
    /// `papote.file`: the file open in the focused tab, relative to the workspace folder.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub file: Option<String>,
    /// One-off values for `env.*` names the machine lacks, for this start only; never stored.
    #[serde(default)]
    #[ts(optional, as = "Option<BTreeMap<String, String>>")]
    pub env: BTreeMap<String, String>,
}

/// `prepared.render` result.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(tag = "status", rename_all = "camelCase")]
#[ts(export)]
pub enum PreparedRenderResult {
    /// The template rendered.
    #[serde(rename_all = "camelCase")]
    Rendered {
        /// The text a start sends.
        text: String,
        /// The env names the template used, with whether the machine has each. Never their
        /// values (they are in `text`).
        env: Vec<EnvUse>,
        /// The `papote.*` values the template used.
        papote: BTreeMap<String, String>,
        /// The names of the inputs the template used.
        inputs: Vec<String>,
    },
    /// The template failed: a syntax error, a value it reads that is undefined, or an env
    /// variable neither the machine nor the request has (its message names it).
    #[serde(rename_all = "camelCase")]
    Failed {
        /// The line of the template, from 1, when known.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[ts(optional, type = "number")]
        line: Option<usize>,
        /// What is wrong, in a sentence.
        message: String,
    },
}

/// `prepared.start` result.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct PreparedStartResult {
    /// The new conversation, its first message sent.
    pub conversation: ConversationId,
}

impl App {
    /// Renders the preset of `p` through the core, reading the machine only for what the
    /// template names, and answers it with the result. A request the core refuses is `-32602`;
    /// a template that fails is a [`PreparedRenderResult::Failed`].
    async fn render_prepared(
        &self,
        p: PreparedRunParams,
    ) -> Result<(PreparedPreset, PreparedRenderResult), RpcError> {
        let (preset, workspace) = self.engine.prepared_preset(&p.workspace, &p.preset).await?;
        let mut facts = p.facts;
        facts
            .entry("workspace".into())
            .or_insert_with(|| p.workspace.to_string());
        let req = RunRequest {
            place: p.place,
            facts,
            inputs: p.inputs,
            selection: p.selection,
            file: p.file,
            env: p.env,
        };
        let job = preset.clone();
        let rendered = tokio::task::spawn_blocking(move || {
            let now = jiff::Zoned::now();
            let papote = |name: &str| {
                crate::prepared_sources::papote_value(
                    name,
                    &workspace.name,
                    workspace.folder.as_deref(),
                    &now,
                )
            };
            render_preset(&job, &req, papote, crate::prepared_sources::env_value)
        })
        .await
        .map_err(|e| RpcError::new(codes::INTERNAL, format!("the render stopped: {e}")))?;
        let result = match rendered {
            Ok(r) => PreparedRenderResult::Rendered {
                text: r.text,
                env: r.env,
                papote: r.papote,
                inputs: r.inputs,
            },
            Err(RunError::Invalid(message)) => {
                return Err(RpcError::new(codes::INVALID_PARAMS, message));
            }
            Err(RunError::Template(e)) => PreparedRenderResult::Failed {
                line: e.line,
                message: e.message,
            },
        };
        Ok((preset, result))
    }

    /// `prepared.render`.
    pub(crate) async fn prepared_render(&self, params: Value) -> Result<Value, RpcError> {
        let p: PreparedRunParams = parse_params(params)?;
        to_json(self.render_prepared(p).await?.1)
    }

    /// `prepared.start`.
    pub(crate) async fn prepared_start(&self, params: Value) -> Result<Value, RpcError> {
        let p: PreparedRunParams = parse_params(params)?;
        let workspace = p.workspace.clone();
        let (preset, result) = self.render_prepared(p).await?;
        let text = match result {
            PreparedRenderResult::Rendered { text, .. } => text,
            PreparedRenderResult::Failed { line, message } => {
                let at = line.map(|l| format!("line {l}: ")).unwrap_or_default();
                return Err(RpcError::new(
                    codes::INVALID_PARAMS,
                    format!("the template failed, {at}{message}"),
                ));
            }
        };
        let conversation = self
            .engine
            .create_conversation_with(Some(&workspace), &setup_of(&preset), None)
            .await?;
        self.send_message(&conversation.id, &text, &[]).await?;
        to_json(PreparedStartResult {
            conversation: conversation.id,
        })
    }
}

/// The preset's setup for a new conversation: never an approval level, and without what the
/// workspace lacks (`missing`), which then takes the workspace's default.
fn setup_of(preset: &PreparedPreset) -> ChoicePatch {
    let mut choice = preset.choice.clone().unwrap_or_default();
    choice.approval_mode = None;
    for m in &preset.missing {
        match m.field {
            SetupField::Agent => choice.agent = None,
            SetupField::Provider => choice.provider = None,
            SetupField::Model => choice.model = None,
        }
    }
    choice
}
