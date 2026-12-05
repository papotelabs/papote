//! The `terminal.*` family as the host answers a runner (wiki: Terminal plugin, Where the PTY
//! lives; The person's control; Decisions 1 to 3), in this order, as `browser.*` is:
//! 1. **The grant.** A plugin whose grant in its workspace, read at each request, lacks
//!    `permissions.host: ["terminal"]` is refused (`-32001`), whatever it asks.
//! 2. **The caller.** The runner relays the plugin's params with the id of the message it is
//!    serving ([`RelayedRequest`]); the caller is that message's ([`crate::callers`]): an
//!    agent's tool call acts for its conversation, the call of a view the manifest marks
//!    `actsForPerson` for the person, only while the grant also holds `terminal.person` (read
//!    at each request, like the first; `browser.person` does not stand for it). Another view's
//!    call, one naming no view, or anything else (a timer, a slot call) is refused. A plugin never names the owner: an `owner` param is an
//!    unknown field, refused (`-32602`) like any other.
//! 3. **The request,** parsed strictly (`-32602` for bad params, a `"v"` other than 1 included)
//!    and done on the workspace's registry ([`crate::terminal_link::Terminals`]) under the
//!    session rules of `papote-terminal` ([`Session::check`], [`Sessions::close_as`]). What could
//!    not be done (a limit, a refusal of the rules, an unknown session, no shell) is `-32001`.
//!
//! Answered here: [`TERMINAL_LIST_PROFILES`], [`TERMINAL_LIST_SESSIONS`] and
//! [`TERMINAL_CLOSE`]; [`TERMINAL_CREATE`] in [`crate::requests_terminal_create`] (with the
//! approval mode); [`TERMINAL_WRITE`] and [`TERMINAL_READ`] in [`crate::requests_terminal_io`];
//! [`TERMINAL_RESIZE`], [`TERMINAL_SHARE`], [`TERMINAL_HOLD`], [`TERMINAL_RELEASE`] and
//! [`TERMINAL_RENAME`] in [`crate::requests_terminal_control`]. Any other method is `-32601`.

use papote_core::ids::{TerminalSessionId, WorkspaceSlug};
use papote_core::plugin::browser::RelayedRequest;
use papote_core::plugin::host::HostCapability;
use papote_core::plugin::names::PluginId;
use papote_core::plugin::terminal::{
    TERMINAL_API, TERMINAL_CLOSE, TERMINAL_CREATE, TERMINAL_HOLD, TERMINAL_LIST_PROFILES,
    TERMINAL_LIST_SESSIONS, TERMINAL_READ, TERMINAL_RELEASE, TERMINAL_RENAME, TERMINAL_RESIZE,
    TERMINAL_SHARE, TERMINAL_WRITE,
};
use papote_terminal::profiles::{ProfileId, default_profile};
use papote_terminal::session::{Access, Caller, Close, Owner, Session, SessionError, Sessions};
use serde::Deserialize;
use serde::de::DeserializeOwned;
use serde_json::{Value, json};
use std::path::PathBuf;
use std::sync::{Arc, Weak};

use crate::callers::{self, Callers};
use crate::host::{Inner, lock};
use crate::requests::{Answer, SettingsNow};
use crate::requests_browser::Granted;
use crate::requests_terminal_create::TerminalSettings;
use crate::terminal_link::{TerminalLink, Terminals};
use crate::terminal_titles::short_title;
use crate::{requests_terminal_control as control, requests_terminal_io as io};

/// JSON-RPC: invalid params.
pub(crate) const INVALID_PARAMS: i64 = -32602;
/// JSON-RPC: no such method.
const NO_METHOD: i64 = -32601;
/// The core could not do what was asked.
pub(crate) const REFUSED: i64 = -32001;

/// The workspace's folder now, `None` when it has none or the host is gone.
pub(crate) type FolderNow = Arc<dyn Fn() -> Option<PathBuf> + Send + Sync>;

/// What a runner's `terminal.*` requests are answered with.
#[derive(Clone)]
pub(crate) struct TerminalAccess {
    /// The terminals and the engine's desk.
    pub link: TerminalLink,
    /// The grant check, read at each request.
    pub granted: Granted,
    /// Whether the grant also holds `terminal.person`, read at each request: a view marked
    /// `actsForPerson` is answered as the person only then, whatever the manifest marks.
    pub person_granted: Granted,
    /// Who each message the runner serves is for.
    pub callers: Callers,
    /// The plugin's settings now (`maxSessions`, `shareNewSessions`, …).
    pub settings: SettingsNow,
    /// The workspace's folder now: where the person's sessions start, and one of the two
    /// places an agent's may.
    pub folder: FolderNow,
    /// Its workspace.
    pub ws: WorkspaceSlug,
    /// Its plugin.
    pub plugin: PluginId,
}

impl TerminalAccess {
    /// For `plugin` in `ws`: no terminals, nothing granted, no callers, so every request is
    /// refused. For the tests of other requests.
    #[cfg(test)]
    pub(crate) fn refusing(ws: WorkspaceSlug, plugin: PluginId) -> Self {
        Self {
            link: TerminalLink::default(),
            granted: Arc::new(|| false),
            person_granted: Arc::new(|| false),
            callers: Callers::default(),
            settings: Arc::new(|| None),
            folder: Arc::new(|| None),
            ws,
            plugin,
        }
    }
}

impl Inner {
    /// What answers the `terminal.*` requests of a runner of `plugin` in `ws`, read from this
    /// host at each request: the recorded grant (widened by what is lent), the settings, the
    /// workspace's folder; the sandbox's terminals, none without one.
    pub(crate) fn terminal_access(
        &self,
        ws: &WorkspaceSlug,
        plugin: &PluginId,
        callers: &Callers,
    ) -> TerminalAccess {
        let inner = &self.me;
        let holds = |capability| {
            crate::requests_browser::holds(inner.clone(), ws.clone(), plugin.clone(), capability)
        };
        TerminalAccess {
            link: self
                .sandbox
                .as_ref()
                .map(|s| s.terminal.clone())
                .unwrap_or_default(),
            granted: holds(HostCapability::Terminal),
            person_granted: holds(HostCapability::TerminalPerson),
            callers: callers.clone(),
            settings: crate::requests::settings_now(inner.clone(), ws.clone(), plugin.to_string()),
            folder: folder(inner.clone(), ws.clone()),
            ws: ws.clone(),
            plugin: plugin.clone(),
        }
    }
}

/// The folder of `ws` held by the host `inner`.
pub(crate) fn folder(inner: Weak<Inner>, ws: WorkspaceSlug) -> FolderNow {
    Arc::new(move || lock(&inner.upgrade()?.folders).get(&ws).cloned())
}

/// Who asks, as the session rules see it, with the working folder of an agent's call.
pub(crate) struct Asker {
    pub caller: Caller,
    /// The conversation's working folder, for an agent whose call carried one.
    pub working_folder: Option<PathBuf>,
}

/// What every request needs once the grant and the caller are known.
pub(crate) struct Ctx<'a> {
    pub access: &'a TerminalAccess,
    pub terminals: &'a Arc<Terminals>,
    pub asker: Asker,
    pub method: &'a str,
}

impl Ctx<'_> {
    pub(crate) fn sessions(&self) -> Arc<Sessions> {
        self.terminals
            .sessions(&self.access.ws, &self.access.plugin)
    }

    pub(crate) fn settings(&self) -> TerminalSettings {
        TerminalSettings::read((self.access.settings)().as_ref())
    }

    pub(crate) fn refused(&self, why: impl std::fmt::Display) -> (i64, String) {
        (REFUSED, format!("{}: {why}", self.method))
    }
}

/// Answers `method` with `params` (a [`RelayedRequest`]) for a runner.
pub(crate) async fn answer(access: TerminalAccess, method: String, params: Value) -> Answer {
    let plugin = &access.plugin;
    if !(access.granted)() {
        return Err((
            REFUSED,
            format!(
                "{method}: plugin {plugin} is not granted terminals \
                 (permissions.host: [\"terminal\"])"
            ),
        ));
    }
    let Some(terminals) = access.link.terminals.clone() else {
        return Err((REFUSED, format!("{method}: this Papote runs no terminals")));
    };
    let relayed: RelayedRequest = serde_json::from_value(params).map_err(|e| {
        (
            INVALID_PARAMS,
            format!("{method}: not a relayed request: {e}"),
        )
    })?;
    let asker = relayed
        .serving
        .and_then(|id| access.callers.of(id))
        .ok_or_else(|| {
            (
                REFUSED,
                format!(
                    "{method}: answered only while the plugin serves an agent's tool call or \
                     the person's view"
                ),
            )
        })
        .and_then(|caller| asker(caller).map_err(|why| (REFUSED, format!("{method}: {why}"))))?;
    if matches!(asker.caller, Caller::Person) && !(access.person_granted)() {
        return Err((
            REFUSED,
            format!(
                "{method}: plugin {plugin} is not granted the person's terminals \
                 (permissions.host: [\"terminal.person\"]), so its views do not act for the \
                 person"
            ),
        ));
    }
    let ctx = Ctx {
        access: &access,
        terminals: &terminals,
        asker,
        method: &method,
    };
    let p = relayed.params;
    match method.as_str() {
        TERMINAL_LIST_PROFILES => list_profiles(&ctx, parse(&method, p)?).await,
        TERMINAL_LIST_SESSIONS => list_sessions(&ctx, parse(&method, p)?).await,
        TERMINAL_CREATE => crate::requests_terminal_create::create(&ctx, parse(&method, p)?).await,
        TERMINAL_CLOSE => close(&ctx, parse(&method, p)?).await,
        TERMINAL_WRITE => io::write(&ctx, parse(&method, p)?).await,
        TERMINAL_READ => io::read(&ctx, parse(&method, p)?).await,
        TERMINAL_RESIZE => control::resize(&ctx, parse(&method, p)?).await,
        TERMINAL_SHARE => control::share(&ctx, parse(&method, p)?),
        TERMINAL_HOLD => control::hold(&ctx, parse(&method, p)?),
        TERMINAL_RELEASE => control::release(&ctx, parse(&method, p)?),
        TERMINAL_RENAME => control::rename(&ctx, parse(&method, p)?),
        _ => Err((NO_METHOD, format!("the core answers no {method:?}"))),
    }
}

/// The session rules' caller for the host's: the person only through a view marked
/// `actsForPerson`.
fn asker(caller: callers::Caller) -> Result<Asker, String> {
    match caller {
        callers::Caller::Tool(conversation, working_folder) => Ok(Asker {
            caller: Caller::Agent { conversation },
            working_folder,
        }),
        callers::Caller::Person => Ok(Asker {
            caller: Caller::Person,
            working_folder: None,
        }),
        view @ callers::Caller::View(_) => Err(view
            .page_owner()
            .err()
            .unwrap_or_else(|| "this view does not act for the person".to_owned())),
    }
}

/// `params` read as `T`, refusing an unknown field and a version other than [`TERMINAL_API`].
pub(crate) fn parse<T: DeserializeOwned + Versioned>(
    method: &str,
    params: Value,
) -> Result<T, (i64, String)> {
    let parsed: T =
        serde_json::from_value(params).map_err(|e| (INVALID_PARAMS, format!("{method}: {e}")))?;
    match parsed.version() {
        None | Some(TERMINAL_API) => Ok(parsed),
        Some(v) => Err((
            INVALID_PARAMS,
            format!("{method}: version {v} is not served; this Papote serves {TERMINAL_API}"),
        )),
    }
}

/// A request's `"v"`.
pub(crate) trait Versioned {
    fn version(&self) -> Option<u64>;
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct ListProfiles {
    v: Option<u64>,
    /// Detect again (the settings' **Detect again**).
    #[serde(default)]
    refresh: bool,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct ListSessions {
    v: Option<u64>,
    /// For an agent: also the sessions it may not read, listed without output.
    #[serde(default)]
    all: bool,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct CloseParams {
    v: Option<u64>,
    session: String,
    /// Kill the tree at once instead of hanging up first.
    #[serde(default)]
    force: bool,
}

macro_rules! versioned {
    ($($t:ty),*) => {$(impl $crate::requests_terminal::Versioned for $t { fn version(&self) -> Option<u64> { self.v } })*};
}
versioned!(ListProfiles, ListSessions, CloseParams);
pub(crate) use versioned;

/// `{ profiles: [{ id, name, icon, source, default }], chosenMissing }`: argv and environment
/// are left out, so an agent never sees a profile's command line.
async fn list_profiles(ctx: &Ctx<'_>, p: ListProfiles) -> Answer {
    let detected = ctx.terminals.profiles(p.refresh).await;
    let chosen = ctx.settings().default_profile.map(ProfileId::new);
    let default = default_profile(&detected.profiles, &detected, chosen.as_ref());
    let default_id = default.profile.map(|p| p.id.clone());
    let profiles: Vec<Value> = detected
        .profiles
        .iter()
        .map(|p| {
            json!({ "id": p.id, "name": p.name, "icon": p.icon, "source": p.source,
                "default": Some(&p.id) == default_id.as_ref() })
        })
        .collect();
    Ok(json!({ "profiles": profiles, "chosenMissing": default.chosen_missing }))
}

/// `{ sessions: [...] }`, oldest first, each with what the caller may do with it; never any
/// output. An agent gets the sessions it may read unless `all` asks for every one.
async fn list_sessions(ctx: &Ctx<'_>, p: ListSessions) -> Answer {
    let mut sessions = Vec::new();
    for session in ctx.sessions().list() {
        let access = session.access(&ctx.asker.caller);
        if access == Access::None && !p.all {
            continue;
        }
        sessions.push(entry(ctx, &session, access).await);
    }
    Ok(json!({ "sessions": sessions }))
}

/// One session as `list_sessions` gives it: an agent's `owner` carries its conversation's
/// title as it is now, when it has one ([`crate::terminal_titles`]).
async fn entry(ctx: &Ctx<'_>, session: &Session, access: Access) -> Value {
    let size = session.size();
    let busy = session.busy().await.is_ok_and(|fg| !fg.is_empty());
    let mut entry = json!({
        "session": session.id(), "name": session.name(), "profile": session.profile(),
        "cwd": session.cwd(), "owner": session.owner(), "cols": size.cols(),
        "rows": size.rows(), "share": session.share(), "held": session.held(),
        "access": access, "busy": busy,
        "lastOutputAgoS": session.last_output().map(|at| at.elapsed().as_secs()),
    });
    if let Owner::Agent { conversation } = session.owner() {
        let title = ctx.access.link.titles.title(conversation).await;
        if let (Some(title), Some(owner)) = (
            title.as_deref().and_then(short_title),
            entry["owner"].as_object_mut(),
        ) {
            owner.insert("title".into(), title.into());
        }
    }
    // `state`, and `exitCode` once ended.
    if let (Some(fields), Ok(Value::Object(state))) =
        (entry.as_object_mut(), serde_json::to_value(session.state()))
    {
        fields.extend(state);
    }
    entry
}

/// `{ ended: true, exitCode }` once the session is gone, if the rules let the caller close it.
async fn close(ctx: &Ctx<'_>, p: CloseParams) -> Answer {
    let id = TerminalSessionId::parse(&p.session)
        .map_err(|e| (INVALID_PARAMS, format!("{}: {e}", ctx.method)))?;
    let how = if p.force { Close::Kill } else { Close::HangUp };
    let code = ctx
        .sessions()
        .close_as(&ctx.asker.caller, &id, how)
        .await
        .map_err(|e: SessionError| ctx.refused(e))?;
    // The person's take-over of it, if any, goes with it.
    let (ws, plugin) = (&ctx.access.ws, &ctx.access.plugin);
    ctx.terminals.holds().release(ws, plugin, &id);
    Ok(json!({ "ended": true, "exitCode": code }))
}

#[cfg(test)]
#[path = "requests_terminal_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "requests_terminal_io_tests.rs"]
mod io_tests;

#[cfg(test)]
#[path = "requests_terminal_rename_tests.rs"]
mod rename_tests;

#[cfg(test)]
#[path = "requests_terminal_custom_tests.rs"]
mod custom_tests;

#[cfg(test)]
#[path = "requests_terminal_titles_tests.rs"]
mod titles_tests;
