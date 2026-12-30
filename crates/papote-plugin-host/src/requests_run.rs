//! The `run.*` family as the host answers a runner (wiki: Runner plugin, Where the processes
//! live; Agent tools; Security), in this order, as `terminal.*` is
//! ([`crate::requests_terminal`]):
//! 1. **The grant.** A plugin whose grant in its workspace, read at each request, lacks
//!    `permissions.host: ["run"]` is refused (`-32001`), whatever it asks.
//! 2. **The caller.** The runner relays the plugin's params with the id of the message it is
//!    serving ([`RelayedRequest`]); the caller is that message's ([`crate::callers`]): an
//!    agent's tool call acts for its conversation, the call of a view the manifest marks
//!    `actsForPerson` for the person, only while the grant also holds `run.person` (read at
//!    each request; `terminal.person` and `browser.person` do not stand for it). Another
//!    view's call, one naming no view, or anything else (a slot call) is refused. A timer's
//!    tick (`serving` null) alone is answered for `run.list`, `run.read` and `run.forget`
//!    (the grant still required), and refused `run.start` and `run.stop`; it acts for no one.
//!
//!    A plugin never names the owner: an `owner` param is an unknown field, refused
//!    (`-32602`) like any other.
//! 3. **The request,** parsed strictly (`-32602` for bad params, a `"v"` other than
//!    [`RUN_API`] included) and done on the plugin's table of runs in the workspace
//!    ([`crate::run_link::RunTables`]). What could not be done (a limit, a script already
//!    running, an unknown run, a program not found) is `-32001`, with the sentence
//!    `papote-runs` gives for the person.
//!
//! Who may do what: the person anything; an agent lists and reads every run (Decision 6),
//! starts a script under the approval mode ([`crate::requests_run_start`]), stops its own
//! conversation's runs freely and another's under the approval mode.
//!
//! Answered here: [`RUN_LIST`], [`RUN_READ`], [`RUN_STOP`] and [`RUN_FORGET`]; [`RUN_START`] in
//! [`crate::requests_run_start`]. Any other method is `-32601`.
//!
//! A refusal carries a reason code in `error.data.reason` ([`reason`]), so the plugin
//! branches on it, never on the English message: `not-granted`, `no-runs`, `no-caller`,
//! `not-for-person`, `not-granted-person`, `held`, `no-call`, and those of [`run_reason`].

use papote_core::ids::{ConversationId, ScriptRunId, WorkspaceSlug};
use papote_core::plugin::browser::RelayedRequest;
use papote_core::plugin::host::HostCapability;
use papote_core::plugin::names::PluginId;
use papote_core::plugin::run::{
    RUN_API, RUN_FORGET, RUN_LIST, RUN_READ, RUN_START, RUN_STOP, RunAction, RunHold,
};
use papote_runs::{Owner, RunInfo, Runs};
use serde::Deserialize;
use serde::de::DeserializeOwned;
use serde_json::{Value, json};
use std::ops::Deref;
use std::sync::Arc;

use crate::callers::{self, Callers};
use crate::host::Inner;
use crate::requests::{Answer, Refusal, Reply, SettingsNow};
use crate::requests_browser::Granted;
pub(crate) use crate::requests_run_reason::{reason, run_reason};
use crate::requests_terminal::FolderNow;
use crate::rpc_codes::{INVALID_PARAMS, NO_METHOD, REFUSED};
use crate::run_link::{RunLink, RunTables};
use crate::terminal_titles::short_title;
pub(crate) use crate::versioned_params::versioned;
use crate::versioned_params::{Versioned, parse_at};

/// `run.read`'s `maxBytes` when absent: what one `pump` tick carries (wiki: Runner plugin, Logs
/// and history, "at most 48 KiB per run").
const READ_DEFAULT_BYTES: usize = 48 * 1024;
/// The most `maxBytes` may ask; more is read as this.
const READ_MAX_BYTES: usize = 256 * 1024;

/// What a timer's tick may ask, for a plugin holding `run`: the backend `pump` reads runs with
/// no view open to store their logs (wiki: Runner plugin, Logs and history). Reads are open to
/// every caller (Decision 6); `run.forget` only drops an ended run of the plugin's own table
/// and is not held. `run.start` and `run.stop` need a caller to act for, so stay refused.
const TICK_METHODS: [&str; 3] = [RUN_LIST, RUN_READ, RUN_FORGET];

/// What a runner's `run.*` requests are answered with.
#[derive(Clone)]
pub(crate) struct RunAccess {
    /// The tables of runs and the engine's desk.
    pub link: RunLink,
    /// The grant check, read at each request.
    pub granted: Granted,
    /// Whether the grant also holds `run.person`, read at each request.
    pub person_granted: Granted,
    /// Who each message the runner serves is for.
    pub callers: Callers,
    /// The plugin's settings now (`maxRuns`, `logRingMiB`, `agentsMayStart`).
    pub settings: SettingsNow,
    /// The workspace's folder now: where every run starts from.
    pub folder: FolderNow,
    /// Its workspace.
    pub ws: WorkspaceSlug,
    /// Its plugin.
    pub plugin: PluginId,
}

impl RunAccess {
    /// For `plugin` in `ws`: no runs, nothing granted, no callers, so every request is
    /// refused. For the tests of other requests.
    #[cfg(test)]
    pub(crate) fn refusing(ws: WorkspaceSlug, plugin: PluginId) -> Self {
        Self {
            link: RunLink::default(),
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
    /// What answers the `run.*` requests of a runner of `plugin` in `ws`, read from this host at
    /// each request: the recorded grant (widened by what is lent), the settings, the
    /// workspace's folder; the sandbox's runs, none without one.
    pub(crate) fn run_access(
        &self,
        ws: &WorkspaceSlug,
        plugin: &PluginId,
        callers: &Callers,
    ) -> RunAccess {
        let inner = &self.me;
        let holds = |capability| {
            crate::requests_browser::holds(inner.clone(), ws.clone(), plugin.clone(), capability)
        };
        RunAccess {
            link: self
                .sandbox
                .as_ref()
                .map(|s| s.run.clone())
                .unwrap_or_default(),
            granted: holds(HostCapability::Run),
            person_granted: holds(HostCapability::RunPerson),
            callers: callers.clone(),
            settings: crate::requests::settings_now(inner.clone(), ws.clone(), plugin.to_string()),
            folder: crate::requests_terminal::folder(inner.clone(), ws.clone()),
            ws: ws.clone(),
            plugin: plugin.clone(),
        }
    }
}

/// What every request needs once the grant is checked, whoever asks.
pub(crate) struct Scope<'a> {
    pub access: &'a RunAccess,
    pub tables: &'a Arc<RunTables>,
    pub method: &'a str,
}

impl Scope<'_> {
    pub(crate) fn runs(&self) -> Arc<Runs> {
        self.tables.runs(&self.access.ws, &self.access.plugin)
    }

    /// A `-32001` for `method`, saying `why`, with its reason code.
    pub(crate) fn refuse(&self, reason: &'static str, why: impl std::fmt::Display) -> Refusal {
        refusal(reason, format!("{}: {why}", self.method))
    }

    /// What `papote-runs` could not do, with its reason code.
    pub(crate) fn run_failed(&self, e: &papote_runs::RunError) -> Refusal {
        self.refuse(run_reason(e), e)
    }
}

/// A request that acts for someone: the person, or an agent for its conversation. A timer's
/// tick acts for no one and never gets one.
pub(crate) struct Ctx<'a> {
    pub scope: Scope<'a>,
    /// Who asks.
    pub asker: Owner,
}

impl<'a> Deref for Ctx<'a> {
    type Target = Scope<'a>;

    fn deref(&self) -> &Scope<'a> {
        &self.scope
    }
}

/// A `-32001` with its reason code.
fn refusal(reason: &'static str, message: String) -> Refusal {
    Refusal {
        code: REFUSED,
        message,
        reason: Some(reason),
    }
}

impl Ctx<'_> {
    /// Whether the approval mode lets this agent's `hold` go ahead now ([`RunDesk::ask`]).
    ///
    /// [`RunDesk::ask`]: papote_core::plugin::hold_desk::HoldDesk::ask
    pub(crate) fn approve(
        &self,
        conversation: &ConversationId,
        hold: RunHold,
    ) -> Result<(), Refusal> {
        use papote_core::plugin::hold_desk::HoldVerdict;
        let what = match hold.action {
            RunAction::Start => "the start",
            RunAction::Stop => "the stop",
            RunAction::Restart => "the restart",
        };
        match self
            .access
            .link
            .desk
            .ask(conversation, &self.access.plugin, hold)
        {
            HoldVerdict::Go => Ok(()),
            HoldVerdict::Held => Err(self.refuse(
                reason::HELD,
                format!(
                    "Papote holds this call until the person allows {what}; the agent is told \
                     their answer"
                ),
            )),
            HoldVerdict::NoCall => Err(self.refuse(
                reason::NO_CALL,
                format!(
                    "an agent's run request is answered only during its tool call, where the \
                     person can be asked ({what} was not done)"
                ),
            )),
        }
    }
}

/// Answers `method` with `params` (a [`RelayedRequest`]) for a runner, each refusal as
/// `(code, message)`: [`reply`] without the reason codes, for the tests written against it.
#[cfg(test)]
pub(crate) async fn answer(access: RunAccess, method: String, params: Value) -> Answer {
    reply(access, method, params).await.map_err(Refusal::pair)
}

/// Answers `method` with `params` (a [`RelayedRequest`]) for a runner.
pub(crate) async fn reply(access: RunAccess, method: String, params: Value) -> Reply {
    let plugin = &access.plugin;
    if !(access.granted)() {
        return Err(refusal(
            reason::NOT_GRANTED,
            format!("{method}: plugin {plugin} is not granted runs (permissions.host: [\"run\"])"),
        ));
    }
    let Some(tables) = access.link.tables.clone() else {
        let why = format!("{method}: this Papote runs no scripts");
        return Err(refusal(reason::NO_RUNS, why));
    };
    let relayed: RelayedRequest = serde_json::from_value(params).map_err(|e| {
        (
            INVALID_PARAMS,
            format!("{method}: not a relayed request: {e}"),
        )
    })?;
    let scope = Scope {
        access: &access,
        tables: &tables,
        method: &method,
    };
    let p = relayed.params;
    // A timer's tick serves no message (`serving` is null): it may only read and forget,
    // which act for no one.
    if relayed.serving.is_none() && TICK_METHODS.contains(&method.as_str()) {
        return for_anyone(&scope, p).await;
    }
    let caller = relayed
        .serving
        .and_then(|id| access.callers.of(id))
        .ok_or_else(|| {
            refusal(
                reason::NO_CALLER,
                format!(
                    "{method}: answered only while the plugin serves an agent's tool call or \
                     the person's view (a timer's tick may only list, read and forget)"
                ),
            )
        })?;
    let asker =
        owner(caller).map_err(|why| refusal(reason::NOT_FOR_PERSON, format!("{method}: {why}")))?;
    if asker == Owner::Person && !(access.person_granted)() {
        return Err(refusal(
            reason::NOT_GRANTED_PERSON,
            format!(
                "{method}: plugin {plugin} is not granted the person's runs (permissions.host: \
                 [\"run.person\"]), so its views do not act for the person"
            ),
        ));
    }
    match method.as_str() {
        RUN_START => {
            let ctx = Ctx { scope, asker };
            crate::requests_run_start::start(&ctx, parse(&method, p)?).await
        }
        RUN_STOP => stop(&Ctx { scope, asker }, parse(&method, p)?).await,
        _ => for_anyone(&scope, p).await,
    }
}

/// The requests that act for no one, whoever asks: `run.list`, `run.read`, `run.forget`.
async fn for_anyone(scope: &Scope<'_>, p: Value) -> Reply {
    let method = scope.method;
    match method {
        RUN_FORGET => forget(scope, parse(method, p)?),
        RUN_LIST => Ok(list(scope, parse(method, p)?).await?),
        RUN_READ => read(scope, parse(method, p)?),
        _ => Err((NO_METHOD, format!("the core answers no {method:?}")).into()),
    }
}

/// Whom the caller's requests act for: the person only through a view marked `actsForPerson`.
fn owner(caller: callers::Caller) -> Result<Owner, String> {
    match caller {
        callers::Caller::Tool(conversation, _) => Ok(Owner::Agent { conversation }),
        callers::Caller::Person => Ok(Owner::Person),
        view @ (callers::Caller::View(_) | callers::Caller::Ending(_)) => Err(view
            .page_owner()
            .err()
            .unwrap_or_else(|| "this view does not act for the person".to_owned())),
    }
}

/// `params` read as `T`, refusing an unknown field and a version other than [`RUN_API`].
pub(crate) fn parse<T: DeserializeOwned + Versioned>(
    method: &str,
    params: Value,
) -> Result<T, (i64, String)> {
    parse_at(RUN_API, method, params)
}

/// The run named by a request.
fn run_id(ctx: &Scope<'_>, text: &str) -> Result<ScriptRunId, (i64, String)> {
    ScriptRunId::parse(text).map_err(|e| (INVALID_PARAMS, format!("{}: {e}", ctx.method)))
}

/// A run's record as an answer.
pub(crate) fn record(info: &RunInfo) -> Answer {
    serde_json::to_value(info).map_err(|e| (REFUSED, e.to_string()))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct ListParams {
    v: Option<u64>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct ReadParams {
    v: Option<u64>,
    run: String,
    /// Where to read from: 0 (the default) for the start, else a cursor a read gave back.
    #[serde(default)]
    cursor: u64,
    /// About how many bytes at most; [`READ_DEFAULT_BYTES`] when absent, at most
    /// [`READ_MAX_BYTES`].
    max_bytes: Option<usize>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct StopParams {
    v: Option<u64>,
    run: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct ForgetParams {
    v: Option<u64>,
    run: String,
}

versioned!(ListParams, ReadParams, StopParams, ForgetParams);

/// `{ runs: [record] }`, oldest first: every run the table holds, live and recently ended,
/// whoever started it. An agent's `owner` carries its conversation's title as it is now, when
/// it has one.
async fn list(ctx: &Scope<'_>, _: ListParams) -> Answer {
    let mut runs = Vec::new();
    for info in ctx.runs().list() {
        let mut entry = record(&info)?;
        if let Owner::Agent { conversation } = &info.owner {
            let title = ctx.access.link.titles.title(conversation).await;
            if let (Some(title), Some(owner)) = (
                title.as_deref().and_then(short_title),
                entry["owner"].as_object_mut(),
            ) {
                owner.insert("title".into(), title.into());
            }
        }
        runs.push(entry);
    }
    Ok(json!({ "runs": runs }))
}

/// `{ chunks: [{ stream, ts, text }], cursor, dropped, run: record }`: the log after `cursor`,
/// and the run as it is now, so a reader learns its end in the same answer. Any caller reads
/// any run (Decision 6).
fn read(ctx: &Scope<'_>, p: ReadParams) -> Reply {
    let id = run_id(ctx, &p.run)?;
    let run = ctx.runs().get(&id).map_err(|e| ctx.run_failed(&e))?;
    let max = p
        .max_bytes
        .unwrap_or(READ_DEFAULT_BYTES)
        .clamp(1, READ_MAX_BYTES);
    // The record first: a run read as ended has all its log in the read that follows.
    let info = run.info();
    let log = run.read(p.cursor, max);
    Ok(
        json!({ "chunks": log.chunks, "cursor": log.cursor, "dropped": log.dropped,
        "run": record(&info).map_err(Refusal::from)? }),
    )
}

/// `{}`: drops the ended run and its log from the table, for the plugin to call once it has
/// stored them. Whoever holds the id may: it ends nothing, so it is not held. A live run is
/// refused (`-32001`).
fn forget(ctx: &Scope<'_>, p: ForgetParams) -> Reply {
    let id = run_id(ctx, &p.run)?;
    ctx.runs().forget(&id).map_err(|e| ctx.run_failed(&e))?;
    Ok(json!({}))
}

/// The run's final record, once its whole tree has ended. An agent stops its conversation's
/// runs freely; another's live run (the person's, another conversation's) under the approval
/// mode. A run already ended is answered as it is.
async fn stop(ctx: &Ctx<'_>, p: StopParams) -> Reply {
    let id = run_id(ctx, &p.run)?;
    let run = ctx.runs().get(&id).map_err(|e| ctx.run_failed(&e))?;
    let info = run.info();
    if let Owner::Agent { conversation } = &ctx.asker
        && info.state.is_live()
        && info.owner != ctx.asker
    {
        let started_by = crate::requests_run_start::started_by(&info.owner, &ctx.asker);
        let hold = RunHold {
            action: RunAction::Stop,
            script: info.script.clone(),
            argv: Vec::new(),
            cwd: String::new(),
            run: Some(id.to_string()),
            started_by: Some(started_by.to_owned()),
        };
        ctx.approve(conversation, hold)?;
    }
    Ok(record(&run.stop().await)?)
}

#[cfg(test)]
#[path = "requests_run_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "requests_run_reason_tests.rs"]
mod reason_tests;
