//! `statusRefreshMinutes`, the setting the views poll the status page by: read from the settings,
//! answered by `settings.read` and told to the views as the event `settings` when it changes.

use papote_plugin_sdk::{Args, Outbox, RpcError};
use serde_json::{Value, json};

/// `statusRefreshMinutes`: its default and range (plugin.json says the same).
pub const REFRESH_DEFAULT: u64 = 5;
/// The least `statusRefreshMinutes` accepts.
pub const REFRESH_MIN: u64 = 1;
/// The most `statusRefreshMinutes` accepts.
pub const REFRESH_MAX: u64 = 60;
const REFRESH_RANGE: std::ops::RangeInclusive<u64> = REFRESH_MIN..=REFRESH_MAX;

/// `statusRefreshMinutes` from the settings object: an integer in range, else the default.
pub fn refresh_minutes(settings: &Value) -> u64 {
    settings["statusRefreshMinutes"]
        .as_u64()
        .filter(|m| REFRESH_RANGE.contains(m))
        .unwrap_or(REFRESH_DEFAULT)
}

/// The setting as a plugin holds it.
pub struct RefreshSetting {
    minutes: u64,
    known: bool,
}

impl Default for RefreshSetting {
    fn default() -> Self {
        RefreshSetting {
            minutes: REFRESH_DEFAULT,
            known: false,
        }
    }
}

impl RefreshSetting {
    /// Takes the settings Papote resolved; a change after the first settings is told to the views.
    pub fn apply(&mut self, values: &Value, out: &mut Outbox) {
        let before = self.minutes;
        self.minutes = refresh_minutes(values);
        if self.known && before != self.minutes {
            out.event("settings", self.answer());
        }
        self.known = true;
    }

    /// `settings.read {}`: `{ refreshMinutes }`.
    pub fn read(&self, params: &Value) -> Result<Value, RpcError> {
        Args::new(params)
            .only(&[])
            .map_err(RpcError::invalid_params)?;
        Ok(self.answer())
    }

    fn answer(&self) -> Value {
        json!({ "refreshMinutes": self.minutes })
    }
}
