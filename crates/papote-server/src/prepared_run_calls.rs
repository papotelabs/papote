//! `prepared.render`, `prepared.start` and `prepared.check`, through the core (their params and
//! results: [`crate::prepared_run_methods`]). The machine is read only for what the template
//! names, and never for `prepared.check`.

use crate::methods::App;
use crate::prepared_run_methods::{
    PreparedCheckParams, PreparedCheckResult, PreparedRenderResult, PreparedRunParams,
    PreparedStartResult, setup_of,
};
use crate::rpc::{RpcError, codes, parse_params, to_json};
use jiff::Zoned;
use jiff::tz::TimeZone;
use papote_core::prepared_run::{RunError, RunRequest, check_preset, render_preset};
use papote_core::presets::inputs::conversation_refs;
use papote_core::presets::merge::PreparedPreset;
use serde_json::Value;

/// The instant a render reads `papote.date` and `papote.time` at: `at` as a former render
/// answered it (an RFC 3339 instant), else now; in the machine's time zone.
fn instant(at: Option<&str>) -> Result<Zoned, RpcError> {
    let Some(at) = at else {
        return Ok(Zoned::now());
    };
    at.parse::<jiff::Timestamp>()
        .map(|t| t.to_zoned(TimeZone::system()))
        .map_err(|_| {
            RpcError::new(
                codes::INVALID_PARAMS,
                "`at` must be an instant as `prepared.render` answered it",
            )
        })
}

fn invalid(message: impl Into<String>) -> RpcError {
    RpcError::new(codes::INVALID_PARAMS, message)
}

impl App {
    /// The preset of `p`: its draft (Test start), offered at `p.place` whatever its places, or
    /// the stored one.
    async fn run_preset(
        &self,
        p: &PreparedRunParams,
    ) -> Result<(PreparedPreset, papote_core::conversation::Workspace), RpcError> {
        Ok(match (&p.draft, &p.preset) {
            (Some(draft), id) => {
                let (mut preset, ws) = self
                    .engine
                    .prepared_draft(&p.workspace, id.as_ref(), draft)
                    .await?;
                if !preset.places.contains(&p.place) {
                    preset.places.push(p.place.clone());
                }
                (preset, ws)
            }
            (None, Some(id)) => self.engine.prepared_preset(&p.workspace, id).await?,
            (None, None) => return Err(invalid("`preset` is required without a `draft`")),
        })
    }

    /// Renders the preset of `p` through the core, reading the machine only for what the
    /// template names, and answers it with the result. A request the core refuses is `-32602`;
    /// a template that fails is a [`PreparedRenderResult::Failed`].
    async fn render_prepared(
        &self,
        p: PreparedRunParams,
    ) -> Result<(PreparedPreset, PreparedRenderResult), RpcError> {
        let (preset, workspace) = self.run_preset(&p).await?;
        let now = instant(p.at.as_deref())?;
        let at = now.timestamp().to_string();
        let mut facts = p.facts;
        facts
            .entry("workspace".into())
            .or_insert_with(|| p.workspace.to_string());
        // The titles are read at each render and start, so a rename since the preview makes
        // `prepared.start` answer `changed`.
        let titles = self
            .engine
            .prepared_titles(&p.workspace, conversation_refs(&preset.inputs, &p.inputs))
            .await?;
        let req = RunRequest {
            place: p.place,
            facts,
            inputs: p.inputs,
            selection: p.selection,
            file: p.file,
            env: p.env,
            titles,
        };
        let job = preset.clone();
        let rendered = tokio::task::spawn_blocking(move || {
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
                parts: r.parts,
                at,
                env: r.env,
                papote: r.papote,
                inputs: r.inputs,
                missing_inputs: r.missing_inputs,
            },
            Err(RunError::Invalid(message)) => return Err(invalid(message)),
            Err(RunError::Template(f)) => PreparedRenderResult::Failed {
                line: f.error.line,
                message: f.error.message,
                missing_env: f.missing_env,
                missing_inputs: f.missing_inputs,
                parts: f.parts,
            },
        };
        Ok((preset, result))
    }

    /// `prepared.render`.
    pub(crate) async fn prepared_render(&self, params: Value) -> Result<Value, RpcError> {
        let p: PreparedRunParams = parse_params(params)?;
        to_json(self.render_prepared(p).await?.1)
    }

    /// `prepared.start`: the text rendered now, compared with `expect`, then a conversation
    /// with it as the first message. A conversation whose message could not be sent is deleted
    /// as the plugins' starts do it (hidden, purged after the undo window), never left empty.
    pub(crate) async fn prepared_start(&self, params: Value) -> Result<Value, RpcError> {
        let mut p: PreparedRunParams = parse_params(params)?;
        if p.draft.is_some() {
            return Err(invalid(
                "`prepared.start` takes no `draft`: Test start renders, it never sends",
            ));
        }
        let expect = p.expect.take();
        let workspace = p.workspace.clone();
        let (preset, result) = self.render_prepared(p).await?;
        let text = match result {
            PreparedRenderResult::Rendered {
                text,
                missing_inputs,
                ..
            } => {
                if let Some(name) = missing_inputs.first() {
                    return Err(invalid(format!("input {name:?} is required")));
                }
                text
            }
            PreparedRenderResult::Failed { line, message, .. } => {
                let at = line.map(|l| format!("line {l}: ")).unwrap_or_default();
                return Err(invalid(format!("the template failed, {at}{message}")));
            }
        };
        if expect.is_some_and(|seen| seen != text) {
            return to_json(PreparedStartResult::Changed);
        }
        let conversation = self
            .engine
            .create_preset_conversation(&workspace, &setup_of(&preset), None, &preset.title)
            .await?;
        if let Err(e) = self.send_message(&conversation.id, &text, &[]).await {
            // A failed deletion leaves the empty conversation; the send's error is the answer.
            if let Err(d) = self.engine.delete(&conversation.id).await {
                eprintln!(
                    "papote-server: the conversation {} whose first message was not sent could \
                     not be deleted: {d}",
                    conversation.id
                );
            }
            return Err(e);
        }
        to_json(PreparedStartResult::Started {
            conversation: conversation.id,
        })
    }

    /// `prepared.check`: the draft checked as Save and Test start need it.
    pub(crate) async fn prepared_check(&self, params: Value) -> Result<Value, RpcError> {
        let p: PreparedCheckParams = parse_params(params)?;
        let (preset, _) = self
            .engine
            .prepared_draft(&p.workspace, p.preset.as_ref(), &p.draft)
            .await?;
        to_json(match check_preset(&preset) {
            Ok(_) => PreparedCheckResult::Valid {
                uses: preset.uses,
                needs_dialog: preset.needs_dialog,
                needs: preset.needs,
            },
            Err(e) => PreparedCheckResult::Failed {
                line: e.line,
                message: e.message,
            },
        })
    }
}
