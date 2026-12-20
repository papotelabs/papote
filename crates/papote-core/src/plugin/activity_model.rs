//! A request to a model as an Activity entry, for the person to track usage and cost. The
//! engine writes one for each request: a step of a turn (on a model API, and each step an
//! outside agent reports), and each side call (a title, a compaction's summary, a compact
//! title, an explanation). It is logged under `papote`, the core's own owner, with the model
//! as `target`; a request that failed is `failed` with the provider's error as `reason`.
//! Never the prompt, the answer or a key.

use super::activity::{Activity, ActivityInterface, ActivityOutcome};
use super::names::GrantOwner;
use crate::ids::WorkspaceSlug;
use crate::provider::Usage;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

/// What a model request was made for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, TS)]
#[serde(rename_all = "kebab-case")]
#[ts(export)]
pub enum ModelPurpose {
    /// A step of a conversation's turn.
    Turn,
    /// The model-written title of a conversation.
    Title,
    /// The summary a compaction keeps in place of the older messages.
    Compaction,
    /// The title written for a compaction.
    CompactTitle,
    /// An explanation of a card or a message.
    Explain,
}

/// One model request, as it is logged.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ModelUse {
    /// The provider's id.
    pub provider: String,
    /// The model id at that provider.
    pub model: String,
    /// The conversation it was made for.
    pub conversation: String,
    /// What it was for.
    pub purpose: ModelPurpose,
    /// The tokens it used (summed, for a side call that took several steps).
    pub usage: Usage,
    /// Its cost in millionths of a US dollar.
    pub cost_micros: u64,
}

impl Activity {
    /// The entry of one model request in `workspace`: `failure` is the provider's error when
    /// it failed (`failed`), `None` when it went through (`allowed`).
    pub fn model_request(
        workspace: WorkspaceSlug,
        used: ModelUse,
        failure: Option<String>,
    ) -> Self {
        let outcome = match failure {
            None => ActivityOutcome::Allowed,
            Some(_) => ActivityOutcome::Failed,
        };
        let mut a = Self::one(
            workspace,
            GrantOwner::core(),
            ActivityInterface::Model,
            used.model.clone(),
            outcome,
            0,
            failure,
        );
        a.provider = Some(used.provider);
        a.model = Some(used.model);
        a.input_tokens = Some(used.usage.input_tokens);
        a.output_tokens = Some(used.usage.output_tokens);
        a.cache_read_tokens = Some(used.usage.cache_read_tokens);
        a.cache_write_tokens = Some(used.usage.cache_write_tokens);
        a.cost_micros = Some(used.cost_micros);
        a.conversation = Some(used.conversation);
        a.purpose = Some(used.purpose);
        a
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn used() -> ModelUse {
        ModelUse {
            provider: "anthropic".into(),
            model: "claude-x".into(),
            conversation: "c_1".into(),
            purpose: ModelPurpose::CompactTitle,
            usage: Usage {
                input_tokens: 10,
                output_tokens: 5,
                cache_read_tokens: 3,
                cache_write_tokens: 2,
            },
            cost_micros: 42,
        }
    }

    #[test]
    fn a_model_request_serializes_its_figures_and_others_stay_unchanged() -> Result<(), String> {
        let ws = WorkspaceSlug::parse("main").map_err(|e| e.to_string())?;
        let a = Activity::model_request(ws.clone(), used(), None);
        assert_eq!(a.plugin, GrantOwner::core());
        assert_eq!(a.target, "claude-x");
        assert_eq!(a.outcome, ActivityOutcome::Allowed);
        let v = serde_json::to_value(&a).map_err(|e| e.to_string())?;
        assert_eq!(v["interface"], "model");
        assert_eq!(v["purpose"], "compact-title");
        assert_eq!(v["inputTokens"], 10);
        assert_eq!(v["cacheWriteTokens"], 2);
        assert_eq!(v["costMicros"], 42);
        assert_eq!(v["conversation"], "c_1");
        let back: Activity = serde_json::from_value(v).map_err(|e| e.to_string())?;
        assert_eq!(back, a);
        let failed = Activity::model_request(ws.clone(), used(), Some("rate limited".into()));
        assert_eq!(failed.outcome, ActivityOutcome::Failed);
        assert_eq!(failed.reason.as_deref(), Some("rate limited"));
        // Any other interface carries none of these fields.
        let plain = Activity::one(
            ws,
            GrantOwner::core(),
            ActivityInterface::Process,
            "git".into(),
            ActivityOutcome::Allowed,
            0,
            None,
        );
        let v = serde_json::to_value(&plain).map_err(|e| e.to_string())?;
        for key in ["provider", "model", "inputTokens", "costMicros", "purpose"] {
            assert!(v.get(key).is_none(), "{key}");
        }
        assert_eq!(json!(v["interface"]), "process");
        Ok(())
    }
}
