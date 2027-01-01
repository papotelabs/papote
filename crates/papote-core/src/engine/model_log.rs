//! One Activity entry for each request to a model ([`crate::plugin::activity_model`]): a step
//! of a turn, and a side call. It goes through the gateway's activity sink, as an MCP link's
//! call does ([`Engine::with_activity_sink`]); a conversation outside a workspace, or an engine
//! without the sink, logs nothing.

use super::{Engine, run::Run};
use crate::conversation::Conversation;
use crate::plugin::activity::Activity;
use crate::plugin::activity_model::{ModelPurpose, ModelUse};
use crate::provider::{Provider, Usage};

/// The request of `conv` to `model` at `provider` for `purpose`, with the cost of `usage` at
/// the provider's price.
pub(super) fn model_use(
    provider: &dyn Provider,
    conv: &Conversation,
    purpose: ModelPurpose,
    model: &str,
    usage: Usage,
) -> ModelUse {
    ModelUse {
        provider: provider.name().to_owned(),
        model: model.to_owned(),
        conversation: conv.id.to_string(),
        purpose,
        usage,
        cost_micros: provider.price(model).cost_micros(&usage),
    }
}

impl Engine {
    /// Writes the entry of a step of `run`'s turn on a model API: one request, at the model
    /// the run chose.
    pub(super) fn log_step(
        &self,
        run: &Run,
        provider: &dyn Provider,
        usage: Usage,
        failure: Option<String>,
    ) {
        let model = &run.choice.model;
        let used = model_use(provider, &run.conv, ModelPurpose::Turn, model, usage);
        self.log_model(&run.conv, used, failure);
    }

    /// Writes the entry of `used`, made for `conv`: `failure` is the provider's error text,
    /// when the request failed. Never the prompt or the answer.
    pub(super) fn log_model(&self, conv: &Conversation, used: ModelUse, failure: Option<String>) {
        // A secret conversation leaves no record of its calls.
        if conv.secret {
            return;
        }
        let Some(workspace) = &conv.workspace else {
            return;
        };
        let entry = Activity::model_request(workspace.clone(), used, failure);
        // The gateway's activity sink takes every entry, not only grant changes.
        self.gateway.log_grant(&[entry]);
    }
}
