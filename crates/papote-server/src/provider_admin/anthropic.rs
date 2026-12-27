//! The Anthropic key check of [`ProviderAdmin`]: where the key is now, alone, without a Detect.

use super::{AdminError, ProviderAdmin};
use papote_core::provider_list::{ApiKeyCheck, ApiKeyFound, Detection};

impl ProviderAdmin {
    /// Checks where the Anthropic API key is again, alone, and when its place changed (a key
    /// saved or removed in the secret store, the store locked or unlocked), chooses again and
    /// replaces the engine's set as a Detect does, the rest of the last detection kept. Waits
    /// for a Detect under way, so its older reading never lands after this one. Answers the
    /// place now and whether it changed; a detector that cannot check it apart answers the
    /// place held, unchanged.
    pub async fn refresh_anthropic_key(&self) -> Result<(ApiKeyFound, bool), AdminError> {
        self.refresh_key(false).await
    }

    /// [`ProviderAdmin::refresh_anthropic_key`] after a change of the secret store: a key saved
    /// in Papote may have been replaced by another in the same place, so what the API said of
    /// the old one (a refusal above all) is forgotten, and answers moved when it was.
    pub async fn refresh_anthropic_key_after_secret_change(
        &self,
    ) -> Result<(ApiKeyFound, bool), AdminError> {
        self.refresh_key(true).await
    }

    /// `invalidate`: a key still `Stored` has its recorded check dropped, as a move of place does.
    async fn refresh_key(&self, invalidate: bool) -> Result<(ApiKeyFound, bool), AdminError> {
        let _running = self.detecting.lock().await;
        let found = self.detector.anthropic_key().await;
        let mut state = self.state.lock().await;
        let held = state.detection.anthropic_key;
        let stale = invalidate
            && found == Some(ApiKeyFound::Stored)
            && state.detection.anthropic_check != ApiKeyCheck::NotChecked;
        let Some(found) = found.filter(|f| *f != held || stale) else {
            return Ok((held, false));
        };
        // A key in another place is a key the API has not been asked about.
        let detection = Detection {
            anthropic_key: found,
            anthropic_check: ApiKeyCheck::NotChecked,
            ..state.detection.clone()
        };
        let saved = self.store.provider_default().await?;
        let detected_at = state.detected_at;
        self.apply(&mut state, detection, detected_at, saved)?;
        Ok((found, true))
    }
}
