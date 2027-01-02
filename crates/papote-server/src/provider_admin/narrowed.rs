//! One provider checked again alone ([`ProviderAdmin::detect_one`]), for a plugin's
//! `provider.detect`, and who is told each change of the provider list
//! ([`ProviderAdmin::on_change`]).

use super::{AdminError, OnChange, ProviderAdmin};
use papote_core::provider_list::ProvidersView;
use papote_core::provider_pick::Picked;
use std::sync::atomic::Ordering;

impl ProviderAdmin {
    /// Binds who is told the whole view after each change of the list (a Detect, a provider
    /// checked again, a default chosen, the Anthropic key moved): the server's hub, which tells
    /// every window. A second call changes nothing.
    pub fn on_change(&self, tell: OnChange) {
        let _ = self.on_change.set(tell);
    }

    /// Checks `provider` again, alone, then chooses again and replaces the engine's set as a
    /// Detect does: every other provider keeps its last check, and the saved default is read,
    /// never written. A turn already running keeps the providers it started with. Waits for a
    /// Detect under way, and answers its list when one ended meanwhile (it checked `provider`
    /// too). A detector that cannot check `provider` apart runs the whole Detect. On an error
    /// nothing changed.
    pub async fn detect_one(&self, provider: Picked) -> Result<ProvidersView, AdminError> {
        let seen = self.finished.load(Ordering::Acquire);
        let running = self.detecting.lock().await;
        if self.finished.load(Ordering::Acquire) != seen {
            return Ok(self.list().await);
        }
        let Some(fresh) = self.detector.detect_one(provider).await else {
            drop(running);
            return self.detect().await;
        };
        let mut state = self.state.lock().await;
        let detection = state.detection.with_one(provider, &fresh);
        let saved = self.store.provider_default().await?;
        let detected_at = state.detected_at;
        self.apply(&mut state, detection, detected_at, saved)?;
        Ok(self.view(&state))
    }
}
