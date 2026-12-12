//! `terminal.create` (wiki: Terminal plugin, The person's control; Decision 3): starts a session
//! for the caller, in the plugin's registry of its workspace.
//!
//! - **The profile** is a detected one, named by `profile` or the default (`defaultProfile`,
//!   else the fallbacks of `default_profile`), or the person's own given whole as `custom`
//!   (step 19, [`crate::requests_terminal_custom`]): the plugin keeps custom profiles in its
//!   `${data}`, the core checks the one it is handed. Only the person starts one; an agent's
//!   `custom` is refused (`-32001`). `profile` and `custom` together are `-32602`.
//! - **The folder.** The person's session starts in `cwd` (relative to the workspace's folder)
//!   or the workspace's folder. An agent's starts in `cwd` or its call's working folder (the
//!   conversation's own, else the workspace's), and `cwd` must lie inside the workspace's folder
//!   or that working folder: a courtesy, since a shell can `cd` anywhere, but it keeps an
//!   agent's sessions where its work is. A `cwd` written as a network path (two leading
//!   slashes, `\\?\` forms included) is refused from its text, and the folder is looked up on
//!   disk only after an agent's creation is approved.
//! - **An agent's creation** needs `agentsMayCreate` (default on) and follows the
//!   conversation's approval mode, through the engine's desk ([`CreateDesk::ask`]): held for the
//!   person, the request is refused and the engine shows the gate's card.
//! - **The limits** and the starting share are the plugin's settings when it is asked
//!   (`maxSessions`, `replayKiB`, `scrollbackLines`, `agentLogLines`, `shareNewSessions`).

use papote_core::plugin::granted_roots::is_network_path;
use papote_core::plugin::terminal::{CreateHold, CreateVerdict};
use papote_terminal::emulator::TermSize;
use papote_terminal::profiles::{Profile, ProfileId, default_profile};
use papote_terminal::session::{Caller, Close, Limits, NewSession, Owner, Share};
use serde::Deserialize;
use serde_json::{Value, json};
use std::ops::RangeInclusive;
use std::path::{Path, PathBuf};

use crate::requests::Answer;
use crate::requests_terminal::{Ctx, versioned};
use crate::requests_terminal_custom::{self as custom, CustomProfile};
use crate::rpc_codes::INVALID_PARAMS;

/// The columns a session may have, as `terminal.resize` allows.
const COLS: RangeInclusive<u16> = 20..=400;
/// The rows a session may have.
const ROWS: RangeInclusive<u16> = 5..=200;
/// A new session's size when none is asked: 120 × 30.
const DEFAULT_SIZE: (u16, u16) = (120, 30);
/// The range of `agentReadChars`.
const READ_CHARS: RangeInclusive<usize> = 1_000..=200_000;
const READ_CHARS_DEFAULT: usize = 20_000;
/// The range of `agentReadLines`.
const READ_LINES: RangeInclusive<usize> = 1..=2_000;
const READ_LINES_DEFAULT: usize = 200;
/// `agentWaitMaxS` when not set.
const WAIT_MAX_S_DEFAULT: u64 = 100;

/// The plugin's settings `terminal.*` reads, each falling back to its default when absent or
/// of the wrong type; `papote-terminal` clamps the limits to their ranges.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct TerminalSettings {
    /// `defaultProfile`; `None` when empty.
    pub default_profile: Option<String>,
    /// `shareNewSessions`: `none` or `read`.
    pub share_new_sessions: Share,
    /// `agentsMayCreate`.
    pub agents_may_create: bool,
    /// `maxSessions`, `replayKiB`, `scrollbackLines`, `agentLogLines`.
    pub limits: Limits,
    /// `agentReadChars`: a read's cap in characters, clamped to [`READ_CHARS`].
    pub read_chars: usize,
    /// `agentReadLines`: a read's default and cap in lines, clamped to [`READ_LINES`].
    pub read_lines: usize,
    /// `agentWaitMaxS`: the longest `wait.timeoutS` (`papote-terminal` clamps it).
    pub wait_max_s: u64,
}

impl TerminalSettings {
    /// From the resolved settings object (`settings.get`'s answer); the defaults for `None`.
    pub(crate) fn read(values: Option<&Value>) -> Self {
        let get = |key: &str| values.and_then(|v| v.get(key));
        let size = |key: &str, default: usize| {
            get(key)
                .and_then(Value::as_u64)
                .and_then(|n| usize::try_from(n).ok())
                .unwrap_or(default)
        };
        let base = Limits::default();
        let share = match get("shareNewSessions").and_then(Value::as_str) {
            Some("read") => Share::Read,
            _ => Share::None,
        };
        Self {
            default_profile: get("defaultProfile")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_owned),
            share_new_sessions: share,
            agents_may_create: get("agentsMayCreate")
                .and_then(Value::as_bool)
                .unwrap_or(true),
            limits: Limits {
                max_sessions: size("maxSessions", base.max_sessions),
                replay_bytes: size("replayKiB", base.replay_bytes / 1024).saturating_mul(1024),
                scrollback_lines: size("scrollbackLines", base.scrollback_lines),
                log_lines: size("agentLogLines", base.log_lines),
            },
            read_chars: size("agentReadChars", READ_CHARS_DEFAULT)
                .clamp(*READ_CHARS.start(), *READ_CHARS.end()),
            read_lines: size("agentReadLines", READ_LINES_DEFAULT)
                .clamp(*READ_LINES.start(), *READ_LINES.end()),
            wait_max_s: get("agentWaitMaxS")
                .and_then(Value::as_u64)
                .unwrap_or(WAIT_MAX_S_DEFAULT),
        }
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct CreateParams {
    v: Option<u64>,
    /// A detected profile's id; the default profile when absent and `custom` is too.
    profile: Option<String>,
    /// The person's own profile, given whole; exclusive with `profile`.
    custom: Option<CustomProfile>,
    /// The folder; see the module's documentation.
    cwd: Option<String>,
    /// At most 60 characters, cut by the session; absent for the automatic name.
    name: Option<String>,
    cols: Option<u16>,
    rows: Option<u16>,
}

versioned!(CreateParams);

/// `{ session, name, profile, cwd, link }`.
pub(crate) async fn create(ctx: &Ctx<'_>, p: CreateParams) -> Answer {
    let size = size(ctx.method, p.cols, p.rows)?;
    let settings = ctx.settings();
    if matches!(ctx.asker.caller, Caller::Agent { .. }) && !settings.agents_may_create {
        return Err(ctx.refused(
            "the person has turned off agents opening terminals (the setting agentsMayCreate)",
        ));
    }
    let profile = match (p.profile.as_deref(), p.custom) {
        (Some(_), Some(_)) => {
            return Err((
                INVALID_PARAMS,
                format!("{}: give profile or custom, not both", ctx.method),
            ));
        }
        (_, Some(c)) => custom::profile(ctx, c).await?,
        (asked, None) => profile(ctx, asked, &settings).await?,
    };
    // Nothing on disk is touched for the folder before the approval: a network path is refused
    // from its text, and the folder is resolved only once the creation may go ahead.
    let cwd = asked_cwd(ctx, p.cwd.as_deref())?;
    let owner = match &ctx.asker.caller {
        Caller::Person => Owner::Person,
        Caller::Agent { conversation } => {
            approve(ctx, conversation, &profile, &cwd)?;
            Owner::Agent {
                conversation: conversation.clone(),
            }
        }
    };
    // Checked against its resolved form, but the session starts in `cwd` as asked: the folder
    // rule is a courtesy, not a boundary (a shell can `cd` anywhere), and the resolved form may
    // be a `\\?\` path, which Windows shells refuse as their folder.
    check_cwd(ctx, &cwd).await?;
    let sessions = ctx.sessions();
    let new = NewSession {
        share: Share::starting(&owner, settings.share_new_sessions),
        profile,
        cwd,
        size,
        owner,
        name: p.name,
    };
    let session = sessions
        .create(new, settings.limits)
        .await
        .map_err(|e| ctx.refused(e))?;
    let (ws, plugin) = (&ctx.access.ws, &ctx.access.plugin);
    if !ctx.terminals.is_current(ws, plugin, &sessions) {
        // The plugin was removed while the session started: it goes with the others.
        let _ = sessions.close(session.id(), Close::Kill).await;
        return Err(ctx.refused("the plugin was removed from this workspace"));
    }
    Ok(json!({
        "session": session.id(), "name": session.name(), "profile": session.profile(),
        "cwd": session.cwd(), "link": format!("terminal:{}", session.id()),
    }))
}

pub(crate) fn size(
    method: &str,
    cols: Option<u16>,
    rows: Option<u16>,
) -> Result<TermSize, (i64, String)> {
    let cols = cols.unwrap_or(DEFAULT_SIZE.0);
    let rows = rows.unwrap_or(DEFAULT_SIZE.1);
    if !COLS.contains(&cols) || !ROWS.contains(&rows) {
        return Err((
            INVALID_PARAMS,
            format!(
                "{method}: a terminal is {} to {} columns and {} to {} rows",
                COLS.start(),
                COLS.end(),
                ROWS.start(),
                ROWS.end()
            ),
        ));
    }
    Ok(TermSize::new(cols, rows))
}

/// The detected profile `asked`, else the default one.
async fn profile(
    ctx: &Ctx<'_>,
    asked: Option<&str>,
    settings: &TerminalSettings,
) -> Result<Profile, (i64, String)> {
    let detected = ctx.terminals.profiles(false).await;
    let found = match asked {
        Some(id) => detected
            .profiles
            .iter()
            .find(|p| p.id.as_str() == id)
            .ok_or_else(|| {
                (
                    INVALID_PARAMS,
                    format!(
                        "{}: no profile {id:?}; terminal.list_profiles lists them",
                        ctx.method
                    ),
                )
            })?,
        None => {
            let chosen = settings.default_profile.clone().map(ProfileId::new);
            default_profile(&detected.profiles, &detected, chosen.as_ref())
                .profile
                .ok_or_else(|| ctx.refused("no shell was found on this machine"))?
        }
    };
    Ok(found.clone())
}

/// The folder the session starts in, by the rules of the module's documentation, made absolute
/// without touching the disk. A `cwd` written as a network path (`\\server\share`, `//server`,
/// `\\?\UNC\…`, any `\\?\` or `\\.\` form) is refused from its text, for the person too:
/// resolving it would have Windows open an SMB connection and send the person's NTLM hash
/// before anything is shown (wiki: Threat model, Windows UNC / NTLM leak).
fn asked_cwd(ctx: &Ctx<'_>, asked: Option<&str>) -> Result<PathBuf, (i64, String)> {
    if asked.is_some_and(is_network_path) {
        return Err((
            INVALID_PARAMS,
            format!(
                "{}: cwd is a network path (it starts with two slashes); a terminal starts in \
                 a local folder",
                ctx.method
            ),
        ));
    }
    let workspace = (ctx.access.folder)();
    let base = match &ctx.asker.caller {
        Caller::Person => workspace,
        Caller::Agent { .. } => ctx.asker.working_folder.clone().or(workspace),
    };
    let path = match (asked.map(Path::new), &base) {
        (Some(p), _) if p.is_absolute() => p.to_path_buf(),
        (Some(p), Some(base)) => base.join(p),
        (None, Some(base)) => base.clone(),
        (_, None) => {
            return Err(
                ctx.refused("this workspace has no folder: give an absolute cwd (the person only)")
            );
        }
    };
    std::path::absolute(&path).map_err(|e| ctx.refused(e))
}

/// Checks that `path` (from [`asked_cwd`]) is an existing folder and, for an agent, that it
/// lies inside the workspace's folder or the call's working folder once links are resolved.
async fn check_cwd(ctx: &Ctx<'_>, path: &Path) -> Result<(), (i64, String)> {
    let Ok(real) = tokio::fs::canonicalize(path).await else {
        return Err((
            INVALID_PARAMS,
            format!("{}: no folder {}", ctx.method, path.display()),
        ));
    };
    if !tokio::fs::metadata(&real).await.is_ok_and(|m| m.is_dir()) {
        return Err((
            INVALID_PARAMS,
            format!("{}: {} is not a folder", ctx.method, path.display()),
        ));
    }
    if let Caller::Agent { .. } = ctx.asker.caller {
        let roots = [(ctx.access.folder)(), ctx.asker.working_folder.clone()];
        let mut inside = false;
        for root in roots.into_iter().flatten() {
            if let Ok(root) = tokio::fs::canonicalize(&root).await {
                inside |= real.starts_with(&root);
            }
        }
        if !inside {
            return Err(ctx.refused(format!(
                "{} is outside the workspace's folder and the conversation's working folder",
                path.display()
            )));
        }
    }
    Ok(())
}

/// Whether the conversation's approval mode lets this agent's creation go ahead now.
fn approve(
    ctx: &Ctx<'_>,
    conversation: &papote_core::ids::ConversationId,
    profile: &Profile,
    cwd: &Path,
) -> Result<(), (i64, String)> {
    let hold = CreateHold {
        profile: profile.id.to_string(),
        profile_name: profile.name.clone(),
        argv: profile.argv.clone(),
        cwd: cwd.display().to_string(),
    };
    match ctx
        .access
        .link
        .creates
        .ask(conversation, &ctx.access.plugin, hold)
    {
        CreateVerdict::Go => Ok(()),
        CreateVerdict::Held => Err(ctx.refused(
            "Papote holds this call until the person allows the terminal; the agent is told \
             their answer",
        )),
        CreateVerdict::NoCall => Err(ctx.refused(
            "an agent's terminal is opened only during its tool call, where the person can be \
             asked",
        )),
    }
}
