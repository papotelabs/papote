//! Background activities over the API ([`papote_core::background`]): the status bar's tray.
//!
//! - **The list** is the topic `background` ([`BackgroundSnapshot`]): `sub` answers the
//!   activities running now, of every workspace and of none, then a `patch` for each one that
//!   begins or changes (`set ["slots", i]` with the activity) or ends (with `null`).
//! - **The shell's own** go through `background.begin` (answers the activity's id),
//!   `background.update` and `background.end`: for its own work, the desktop app's (`part:
//!   "app"`) and a plugin view's (`plugin` and `workspace`). An activity belongs to the
//!   connection that began it: another connection's update is `-32001`, and what a connection
//!   left running ends when it closes ([`App::release_background`]).
//! - **A plugin view's** is begun only for a plugin added to that workspace: an unknown
//!   workspace, an invented plugin or one not added there is `-32001` with
//!   `NotFoundData { reason }` (`unknown-workspace`, `not-added`), as `plugin.state.*` answer
//!   it, so the tray never shows work signed by a plugin the workspace does not have.
//! - **The server's own** long work holds a guard ([`App::in_background`]).
//!
//! [`BackgroundSnapshot`]: papote_core::background::BackgroundSnapshot

use crate::hub::ConnId;
use crate::methods::App;
use crate::rpc::{RpcError, codes, parse_params, to_json};
use papote_core::background::wire::{
    BACKGROUND_BEGIN, BACKGROUND_END, BACKGROUND_UPDATE, BackgroundBeginParams,
    BackgroundBeginResult, BackgroundEndParams, BackgroundUpdateParams,
};
use papote_core::background::{
    BackgroundBegin, BackgroundError, BackgroundGuard, BackgroundOwner, BackgroundSource,
};
use serde_json::{Value, json};

impl From<BackgroundError> for RpcError {
    fn from(e: BackgroundError) -> Self {
        let code = match e {
            BackgroundError::NoLabel | BackgroundError::NoWorkspace => codes::INVALID_PARAMS,
            // Not possible now: one of the caller's must end first.
            BackgroundError::TooMany(_) | BackgroundError::Full => codes::CONFLICT,
            BackgroundError::NotFound => codes::NOT_FOUND,
            BackgroundError::Detached => codes::INTERNAL,
        };
        RpcError::new(code, e.to_string())
    }
}

impl App {
    /// `background.*` methods of connection `conn`; `None` for another method.
    pub(crate) async fn call_background_method(
        &self,
        method: &str,
        conn: ConnId,
        params: Value,
    ) -> Option<Result<Value, RpcError>> {
        let owner = BackgroundOwner::Client(conn);
        Some(match method {
            BACKGROUND_BEGIN => self.background_begin(owner, params).await,
            BACKGROUND_UPDATE => self.background_update(&owner, params),
            BACKGROUND_END => self.background_end(&owner, params),
            _ => return None,
        })
    }

    async fn background_begin(
        &self,
        owner: BackgroundOwner,
        params: Value,
    ) -> Result<Value, RpcError> {
        let p: BackgroundBeginParams = parse_params(params)?;
        let begin = p
            .into_begin()
            .map_err(|e| RpcError::new(codes::INVALID_PARAMS, e))?;
        // A view's: only for a plugin the workspace has. Read from the store, as every other
        // call the shell makes for a view is checked.
        if let (BackgroundSource::Plugin { plugin }, Some(workspace)) =
            (&begin.source, &begin.workspace)
        {
            let grant = self.plugins.grant_of(workspace, plugin.as_str()).await?;
            // Nor for one held back there (its grant given to another copy): nothing of it runs.
            if let Some(why) = self.plugins.held_back(&grant) {
                let why = format!("{plugin} is held back in this workspace: {why}");
                return Err(papote_core::plugin::PluginError::Unavailable(why).into());
            }
        }
        let id = self.background.begin(owner, begin)?;
        to_json(BackgroundBeginResult { id })
    }

    fn background_update(&self, owner: &BackgroundOwner, params: Value) -> Result<Value, RpcError> {
        let p: BackgroundUpdateParams = parse_params(params)?;
        let (id, update) = p.into_update();
        self.background.update(owner, &id, update)?;
        Ok(json!({}))
    }

    /// Ending one that ended already (its connection's own end raced a cleanup) is no error.
    fn background_end(&self, owner: &BackgroundOwner, params: Value) -> Result<Value, RpcError> {
        let p: BackgroundEndParams = parse_params(params)?;
        self.background.end(owner, &p.id);
        Ok(json!({}))
    }

    /// Ends what connection `conn` left running: it closed.
    pub(crate) fn release_background(&self, conn: ConnId) {
        self.background.end_owner(&BackgroundOwner::Client(conn));
    }

    /// Shows the server's own work in the tray until the guard is dropped. Never fails the work:
    /// past the cap the guard is inert.
    pub(crate) fn in_background(&self, begin: BackgroundBegin) -> BackgroundGuard {
        self.background.scope(begin)
    }
}
