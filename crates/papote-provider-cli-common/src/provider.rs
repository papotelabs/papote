//! The provider of a [`Cli`]: an **outside agent** ([`OutsideAgent`]), the CLI running the
//! whole loop, each segment of a turn one process ([`Cli::start`]).

use crate::cli::Cli;
use crate::models::{PENDING, models, prices};
use crate::shared::{Config, Shared};
use async_trait::async_trait;
use papote_core::choice::{ModelOption, ProviderKind};
use papote_core::ids::ConversationId;
use papote_core::outside::{OutsideAgent, SegmentRequest, SegmentStream};
use papote_core::provider::{
    EventStream, ModelPrice, ModelRequest, Provider, ProviderError, ProviderErrorKind,
};
use std::sync::Arc;

/// The provider of the CLI `C`.
pub struct CliProvider<C: Cli> {
    shared: Arc<Shared<C>>,
}

impl<C: Cli> CliProvider<C> {
    /// A provider running `config.program`.
    pub fn new(config: Config) -> Self {
        Self {
            shared: Arc::new(Shared::new(config)),
        }
    }
}

#[async_trait]
impl<C: Cli> Provider for CliProvider<C> {
    fn name(&self) -> &str {
        C::ID
    }

    fn label(&self) -> &str {
        C::LABEL
    }

    fn price(&self, model: &str) -> ModelPrice {
        prices::<C>().price(model)
    }

    fn models(&self) -> Vec<ModelOption> {
        models::<C>()
    }

    fn kind(&self) -> ProviderKind {
        ProviderKind::OutsideAgent
    }

    fn outside(&self) -> Option<&dyn OutsideAgent> {
        Some(self)
    }

    async fn stream(&self, _: &ModelRequest) -> Result<Box<dyn EventStream>, ProviderError> {
        Err(ProviderError::new(
            ProviderErrorKind::Other,
            format!("{} runs whole turns, not single model calls", C::LABEL),
        ))
    }
}

#[async_trait]
impl<C: Cli> OutsideAgent for CliProvider<C> {
    /// A stand-in, replaced by the id the CLI names its session with ([`PENDING`]).
    fn new_session_id(&self) -> String {
        format!("{PENDING}{}", crate::random_hex(8).unwrap_or_default())
    }

    async fn start(
        &self,
        request: SegmentRequest,
    ) -> Result<Box<dyn SegmentStream>, ProviderError> {
        Ok(Box::new(C::start(&self.shared, request).await?))
    }

    /// Kills any segment of the conversation still running. The CLI keeps its sessions in its
    /// own folder, which Papote leaves alone.
    async fn forget_conversation(&self, conv: &ConversationId) {
        let killed = self.shared.running.end_conversation(conv);
        if killed > 0 {
            eprintln!(
                "papote-server: {}: {killed} segment(s) of purged {conv} ended",
                C::ID
            );
        }
    }
}

#[cfg(test)]
#[path = "provider_tests.rs"]
mod tests;
