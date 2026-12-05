//! `terminal.resize` and the person's control of a session (wiki: Terminal plugin, The person's
//! control; Decision 2): `terminal.share`, `terminal.hold`, `terminal.release` and
//! `terminal.rename`.
//!
//! - **`resize`** `{ session, cols, rows }` for any caller the rules let resize
//!   ([`Session::resize_as`]): 20 to 400 columns, 5 to 200 rows, as `create` allows.
//! - **`share`** `{ session, share: "none" | "read" | "readWrite" }`, **`hold`** and
//!   **`release`** `{ session }` are **the person's only**: a view marked `actsForPerson`. An
//!   agent asking is refused (`-32001`), whatever the session's share: a conversation never
//!   widens its own reach nor lifts the person's hold. The take-over guards are kept by the
//!   server's `Terminals` ([`crate::terminal_holds`]), with the plugin's views.
//! - **`rename`** `{ session, name }` for whoever may close the session (the person, or the
//!   conversation that opened it while the person does not hold it): `name` trimmed, at most
//!   [`MAX_NAME_CHARS`] characters (`-32602` past it, never cut); empty, blank or `null` gives
//!   the session back its automatic name. Answers `{ name }`, `null` for the automatic one.

use papote_terminal::session::{AccessError, Caller, MAX_NAME_CHARS, Op, Share};
use serde::Deserialize;
use serde_json::json;

use crate::requests::Answer;
use crate::requests_terminal::INVALID_PARAMS;
use crate::requests_terminal::{Ctx, versioned};
use crate::requests_terminal_create::size;
use crate::requests_terminal_io::session;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct ResizeParams {
    v: Option<u64>,
    session: String,
    cols: u16,
    rows: u16,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct ShareParams {
    v: Option<u64>,
    session: String,
    share: Share,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct SessionParams {
    v: Option<u64>,
    session: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct RenameParams {
    v: Option<u64>,
    session: String,
    /// The new name; absent, `null` or blank for the automatic one.
    #[serde(default)]
    name: Option<String>,
}

versioned!(ResizeParams, ShareParams, SessionParams, RenameParams);

/// `{ cols, rows }` once the terminal has the size.
pub(crate) async fn resize(ctx: &Ctx<'_>, p: ResizeParams) -> Answer {
    let size = size(ctx.method, Some(p.cols), Some(p.rows))?;
    let session = session(ctx, &p.session)?;
    session
        .resize_as(&ctx.asker.caller, size)
        .await
        .map_err(|e| ctx.refused(e))?;
    Ok(json!({ "cols": size.cols(), "rows": size.rows() }))
}

/// Refuses an agent: these requests are the person's.
fn person_only(ctx: &Ctx<'_>) -> Result<(), (i64, String)> {
    match ctx.asker.caller {
        Caller::Person => Ok(()),
        Caller::Agent { .. } => Err(ctx.refused(
            "only the person shares, takes over or releases a terminal session, from the \
             Terminal tab",
        )),
    }
}

/// `{ share }` as the session now has it. Refused once the program has ended.
pub(crate) fn share(ctx: &Ctx<'_>, p: ShareParams) -> Answer {
    person_only(ctx)?;
    let session = session(ctx, &p.session)?;
    session.set_share(p.share).map_err(|e| ctx.refused(e))?;
    Ok(json!({ "share": session.share() }))
}

/// `{ held: true }`: agents' writes, resizes and closes are refused until the person releases
/// it or the plugin's last view closes.
pub(crate) fn hold(ctx: &Ctx<'_>, p: SessionParams) -> Answer {
    person_only(ctx)?;
    let session = session(ctx, &p.session)?;
    let sessions = ctx.sessions();
    ctx.terminals
        .holds()
        .hold(&ctx.access.ws, &ctx.access.plugin, &sessions, &session);
    Ok(json!({ "held": session.held() }))
}

/// `{ held }` after giving the session back: false unless another holder remains.
pub(crate) fn release(ctx: &Ctx<'_>, p: SessionParams) -> Answer {
    person_only(ctx)?;
    let session = session(ctx, &p.session)?;
    ctx.terminals
        .holds()
        .release(&ctx.access.ws, &ctx.access.plugin, session.id());
    Ok(json!({ "held": session.held() }))
}

/// `{ name }` as the session now keeps it, `null` for the automatic one. The rule is close's
/// ([`Op::Close`]): the person, or the owner conversation while the person does not hold it.
pub(crate) fn rename(ctx: &Ctx<'_>, p: RenameParams) -> Answer {
    let name = p.name.as_deref().map(str::trim).unwrap_or_default();
    let chars = name.chars().count();
    if chars > MAX_NAME_CHARS {
        let why = format!("a name is at most {MAX_NAME_CHARS} characters, this one is {chars}");
        return Err((INVALID_PARAMS, format!("{}: {why}", ctx.method)));
    }
    let session = session(ctx, &p.session)?;
    session
        .check(&ctx.asker.caller, Op::Close)
        .map_err(|e| match e {
            AccessError::NotOwner => ctx.refused(
                "only the conversation that opened this session, or the person, may rename it",
            ),
            other => ctx.refused(other),
        })?;
    session.rename(Some(name));
    Ok(json!({ "name": session.name() }))
}
