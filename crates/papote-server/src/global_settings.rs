//! The engine's [`GlobalSettings`] over the [`App`]: `papote.get_global_settings` reads what
//! `experimental.get`, `providers.list`, `providers.tiers` and `general.get` answer, and
//! `papote.set_global_settings` changes them over the same code as `experimental.set`
//! ([`App::set_experimental_flag`]), `providers.setDefault`, `providers.setTier` (the
//! [`crate::provider_admin::ProviderAdmin`]) and `general.set` ([`App::patch_general`]). So a
//! change an agent makes is saved where Settings saves it, starts and stops what a flag
//! governs, and is told to every window by the same `experimental.changed` and
//! `general.changed`. A change of the default provider replaces the engine's set at once and is
//! told to every window by `providers.changed` ([`crate::provider_admin::ProviderAdmin::on_change`]),
//! for an agent as for Settings; a tier change is seen at the next `providers.tiers` or
//! `conversation.choices`.
//!
//! The engine is built before the [`App`] that holds it, so the app is bound once it exists
//! ([`LateGlobalSettings::bind`]); a call before that, or after the app is gone, is refused.

use crate::methods::App;
use async_trait::async_trait;
use papote_core::agent_file::Tier;
use papote_core::experimental::ExperimentalFlag;
use papote_core::general::GeneralSetParams;
use papote_core::global_settings::{GlobalSettings, GlobalSettingsNow, NO_GLOBAL_SETTINGS};
use std::sync::{Arc, OnceLock, Weak};

/// The [`GlobalSettings`] the engine is given before the app exists.
#[derive(Default)]
pub struct LateGlobalSettings(OnceLock<Weak<App>>);

impl LateGlobalSettings {
    /// Binds the app; a second call changes nothing.
    pub fn bind(&self, app: &Arc<App>) {
        let _ = self.0.set(Arc::downgrade(app));
    }

    /// The bound app; refused before [`LateGlobalSettings::bind`] or once it is gone.
    fn app(&self) -> Result<Arc<App>, String> {
        self.0
            .get()
            .and_then(Weak::upgrade)
            .ok_or_else(|| NO_GLOBAL_SETTINGS.to_owned())
    }
}

#[async_trait]
impl GlobalSettings for LateGlobalSettings {
    async fn read(&self) -> Result<GlobalSettingsNow, String> {
        let app = self.app()?;
        Ok(GlobalSettingsNow {
            flags: app.experimental.now(),
            providers: app.providers.list().await,
            tiers: app.providers.tiers(),
            saved_tiers: app.providers.saved_tiers(),
            general: app.general.view(),
            saved_title_model: app.general.settings().auto_title_model,
        })
    }

    async fn checked_folder(&self, text: &str) -> Result<String, String> {
        crate::general_methods::checked_root(text)
            .await
            .map_err(|e| e.message)
    }

    async fn set_flag(&self, flag: ExperimentalFlag, enabled: bool) -> Result<(), String> {
        let app = self.app()?;
        let set = app.set_experimental_flag(flag, enabled).await;
        set.map(|_| ()).map_err(|e| e.message)
    }

    async fn set_default_provider(&self, provider: Option<&str>) -> Result<(), String> {
        let app = self.app()?;
        let set = app.providers.set_default(provider).await;
        set.map(|_| ()).map_err(|e| e.to_string())
    }

    async fn set_tier(
        &self,
        provider: &str,
        tier: Tier,
        model: Option<&str>,
    ) -> Result<(), String> {
        let app = self.app()?;
        let set = app.providers.set_tier(provider, tier, model).await;
        set.map(|_| ()).map_err(|e| e.to_string())
    }

    async fn set_general(&self, patch: &GeneralSetParams) -> Result<(), String> {
        let app = self.app()?;
        let set = app.patch_general(patch.clone()).await;
        set.map(|_| ()).map_err(|e| e.message)
    }
}
