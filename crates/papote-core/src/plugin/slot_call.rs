//! `slot.call`: a plugin calls, through the core, the contributors of a slot it offers (wiki:
//! Plugin runtime, Calling the contributors of a slot; decision 26: for the slot's owner only,
//! no general plugin-to-plugin calls).
//!
//! The owner's process sends the request `slot.call` `{ slot, args, live? }`; the host answers
//! it with [`answer`]: the call is refused whole ([`SlotCallRefusal`]) when the caller does not
//! own the slot, the slot is not offered or not `data`, or `args` lacks the offer's `context`;
//! otherwise each contributor's `handler` is called with `{ workspace, slot, args }` and the
//! answer gathers what came back, checked, with one `errors` entry per contributor that failed
//! or was left out. Pure: the calls go through a [`SlotCaller`], which the host bounds in time.

use super::PluginError;
use super::manifest::Manifest;
use super::names::PluginId;
use super::offer::{OfferEntry, SlotKind};
use super::slot_plan::{Contributor, Planned, Skipped, plan};
use crate::ids::WorkspaceSlug;
use async_trait::async_trait;
use futures_util::future::join_all;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};
use ts_rs::TS;

/// The request a plugin sends the core.
pub const SLOT_CALL: &str = "slot.call";
/// Largest `args`, serialized: a live buffer (`liveMaxKB`, 1 MB proposed) with JSON's escapes.
pub const MAX_ARGS_BYTES: usize = 2 * 1024 * 1024;
/// Largest result of one contributor, serialized.
pub const MAX_RESULT_BYTES: usize = 1024 * 1024;
/// Largest sum of the results of one answer, serialized: the answer is one line to the owner,
/// whose channel carries at most 4 MiB a line.
pub const MAX_ANSWER_BYTES: usize = 3 * 1024 * 1024;

/// JSON-RPC: invalid params.
const INVALID_PARAMS: i32 = -32602;
/// Papote: not found or refused.
const NOT_FOUND: i32 = -32001;
/// Papote: plugin unavailable (timeout, protocol, failed start).
const UNAVAILABLE: i32 = -32005;

/// `slot.call`'s params, as the owner sends them.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[ts(export)]
pub struct SlotCallParams {
    /// The slot's full id, `<owner id>.<name>`; the owner must be the caller.
    pub slot: String,
    /// What the contributors get as `args`: at least the offer's `context` fields.
    #[serde(default)]
    #[ts(type = "Record<string, unknown>")]
    pub args: Map<String, Value>,
    /// Only the contributions that asked for live text (`"live": true`) are called: the
    /// editor's unsaved buffer goes to no one else (decision 30).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    #[ts(as = "Option<bool>", optional)]
    pub live: bool,
}

/// One contributor's answer.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct SlotCallResult {
    /// The contributor.
    pub plugin: PluginId,
    /// The contribution: its `handler`.
    pub contribution: String,
    /// Its `priority` (0 when it gave none).
    pub priority: i32,
    /// What the handler answered, as is (a chain step's is the next step's `args`).
    #[ts(type = "unknown")]
    pub result: Value,
}

/// A chain step run.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct SlotCallStep {
    /// The contributor.
    pub plugin: PluginId,
    /// The contribution: its `handler`.
    pub contribution: String,
    /// Its `priority`.
    pub priority: i32,
}

/// A contributor that failed, or a contribution left out.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct SlotCallError {
    /// The contributor.
    pub plugin: PluginId,
    /// Its `handler`, or `#<index>` of an entry without one.
    pub contribution: String,
    /// The JSON-RPC code: the contributor's own, `-32005` for a timeout or an answer the core
    /// refused, `-32001` for a contributor not found, `-32602` for an entry the core cannot use.
    pub code: i32,
    /// Why, for the owner's log or its view.
    pub message: String,
}

/// `slot.call`'s answer.
///
/// - `many`: `results`, in priority order (then the order the plugins were added).
/// - `one`: `results` holds the one contributor called, or nothing.
/// - `chain`: `steps` lists the steps run, in order, and `result` is the last good output (the
///   owner's `args` when no step ran). A step that fails stops the chain: it is in `errors`,
///   and the owner decides what to keep.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct SlotCallAnswer {
    /// The answers of a `many` or `one` slot.
    pub results: Vec<SlotCallResult>,
    /// The steps of a `chain` run.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[ts(as = "Option<Vec<SlotCallStep>>", optional)]
    pub steps: Vec<SlotCallStep>,
    /// A chain's output.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional, type = "Record<string, unknown>")]
    pub result: Option<Value>,
    /// What failed or was left out; the others stand.
    pub errors: Vec<SlotCallError>,
}

/// Why a `slot.call` is refused whole, before any contributor is called.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum SlotCallRefusal {
    /// The params are not `{ slot, args, live? }`, or `args` is too large or lacks a context
    /// field.
    #[error("{0}")]
    Invalid(String),
    /// The slot is not the caller's: only its owner calls its contributors.
    #[error("{caller} cannot call {slot}: only the plugin that offers a slot calls it")]
    NotOwner {
        /// The caller.
        caller: String,
        /// The slot asked.
        slot: String,
    },
    /// The caller offers no such slot.
    #[error("{0} is not a slot its plugin offers")]
    NotOffered(String),
    /// The slot is a view or a menu: there is nothing to call.
    #[error("{0} is not a data slot: there is nothing to call")]
    NotData(String),
    /// `slot.list` of a data slot or a menu: only a view slot's contributors are listed.
    #[error("{0} is not a view slot: slot.list lists the contributors of a view slot")]
    NotView(String),
}

impl SlotCallRefusal {
    /// The JSON-RPC code the owner gets.
    pub fn code(&self) -> i32 {
        match self {
            SlotCallRefusal::NotOwner { .. } | SlotCallRefusal::NotOffered(_) => NOT_FOUND,
            SlotCallRefusal::Invalid(_)
            | SlotCallRefusal::NotData(_)
            | SlotCallRefusal::NotView(_) => INVALID_PARAMS,
        }
    }
}

/// The offer of `slot`, a full id, when `caller` owns it: the id's prefix is the caller's own
/// id and the caller offers the rest. Shared by `slot.call` and `slot.list`.
pub(super) fn owned_offer<'m>(
    caller: &'m Manifest,
    slot: &str,
) -> Result<&'m OfferEntry, SlotCallRefusal> {
    let name = slot
        .strip_prefix(caller.id.as_str())
        .and_then(|rest| rest.strip_prefix('.'))
        .ok_or_else(|| SlotCallRefusal::NotOwner {
            caller: caller.id.to_string(),
            slot: slot.to_owned(),
        })?;
    caller
        .offer
        .get(name)
        .ok_or_else(|| SlotCallRefusal::NotOffered(slot.to_owned()))
}

/// Calls one contributor's handler. The host's: it starts the backend on demand and bounds
/// each call by the handler timeout and the whole `slot.call` by one deadline.
#[async_trait]
pub trait SlotCaller: Send + Sync {
    /// Calls `handler` on `plugin`'s backend with `params`.
    async fn call(
        &self,
        plugin: &PluginId,
        handler: &str,
        params: Value,
    ) -> Result<Value, PluginError>;
}

/// Answers `caller`'s `slot.call` in `workspace`, `added` being the plugins added there, in
/// the order added.
pub async fn answer(
    workspace: &WorkspaceSlug,
    caller: &Manifest,
    params: Value,
    added: &[Contributor<'_>],
    calls: &dyn SlotCaller,
) -> Result<SlotCallAnswer, SlotCallRefusal> {
    let params: SlotCallParams = serde_json::from_value(params)
        .map_err(|e| SlotCallRefusal::Invalid(format!("slot.call: {e}")))?;
    let offer = owned_offer(caller, &params.slot)?;
    if !offer.is_callable() {
        return Err(SlotCallRefusal::NotData(params.slot.clone()));
    }
    let args_size = serde_json::to_vec(&params.args).map_or(usize::MAX, |b| b.len());
    if args_size > MAX_ARGS_BYTES {
        return Err(SlotCallRefusal::Invalid(format!(
            "slot.call: args are {args_size} bytes, more than {MAX_ARGS_BYTES}"
        )));
    }
    offer
        .check_context(&params.args)
        .map_err(|e| SlotCallRefusal::Invalid(format!("slot.call: args {e}")))?;
    let (planned, skipped) = plan(
        &caller.id,
        &params.slot,
        offer,
        &params.args,
        params.live,
        added,
    );
    let mut answer = SlotCallAnswer {
        errors: skipped.into_iter().map(left_out).collect(),
        ..SlotCallAnswer::default()
    };
    let call = Call {
        workspace,
        slot: &params.slot,
        calls,
    };
    if offer.kind == SlotKind::Chain {
        call.chain(planned, params.args, offer, &mut answer).await;
    } else {
        call.each(planned, Value::Object(params.args), &mut answer)
            .await;
    }
    Ok(answer)
}

struct Call<'a> {
    workspace: &'a WorkspaceSlug,
    slot: &'a str,
    calls: &'a dyn SlotCaller,
}

impl Call<'_> {
    async fn one(&self, p: &Planned, args: Value) -> Result<Value, (i32, String)> {
        let params = json!({ "workspace": self.workspace, "slot": self.slot, "args": args });
        let value = self
            .calls
            .call(&p.plugin, &p.handler, params)
            .await
            .map_err(|e| (code_of(&e), e.to_string()))?;
        let size = serde_json::to_vec(&value).map_or(usize::MAX, |b| b.len());
        if size > MAX_RESULT_BYTES {
            return Err((
                UNAVAILABLE,
                format!(
                    "{} answered {size} bytes, more than {MAX_RESULT_BYTES}",
                    p.plugin
                ),
            ));
        }
        Ok(value)
    }

    /// `many` and `one`: every contributor at once; results kept in the planned order.
    async fn each(&self, planned: Vec<Planned>, args: Value, answer: &mut SlotCallAnswer) {
        let outcomes = join_all(planned.iter().map(|p| self.one(p, args.clone()))).await;
        let mut total = 0usize;
        for (p, outcome) in planned.into_iter().zip(outcomes) {
            // A refused result does not count: only the kept ones make the answer's size.
            let value = outcome.and_then(|v| {
                let size = serde_json::to_vec(&v).map_or(usize::MAX, |b| b.len());
                match total.checked_add(size) {
                    Some(sum) if sum <= MAX_ANSWER_BYTES => {
                        total = sum;
                        Ok(v)
                    }
                    _ => Err((
                        UNAVAILABLE,
                        format!(
                            "{} answered {size} bytes, past the {MAX_ANSWER_BYTES} bytes the \
                             answers may hold together",
                            p.plugin
                        ),
                    )),
                }
            });
            match value {
                Ok(result) => answer.results.push(SlotCallResult {
                    plugin: p.plugin,
                    contribution: p.handler,
                    priority: p.priority,
                    result,
                }),
                Err((code, message)) => answer.errors.push(failed(p, code, message)),
            }
        }
    }

    /// `chain`: one after another, each on the previous output, which must keep the offer's
    /// `context`; the first failure stops it.
    async fn chain(
        &self,
        planned: Vec<Planned>,
        args: Map<String, Value>,
        offer: &OfferEntry,
        answer: &mut SlotCallAnswer,
    ) {
        let mut current = Value::Object(args);
        for p in planned {
            let checked = self.one(&p, current.clone()).await.and_then(|v| {
                let shape = match v.as_object() {
                    Some(obj) => offer.check_context(obj),
                    None => Err("is not an object".into()),
                };
                shape.map(|()| v).map_err(|why| {
                    let message = format!(
                        "{} answered a chain step Papote cannot pass on: it {why}",
                        p.plugin
                    );
                    (UNAVAILABLE, message)
                })
            });
            match checked {
                Ok(next) => {
                    answer.steps.push(SlotCallStep {
                        plugin: p.plugin,
                        contribution: p.handler,
                        priority: p.priority,
                    });
                    current = next;
                }
                Err((code, message)) => {
                    answer.errors.push(failed(p, code, message));
                    break;
                }
            }
        }
        answer.result = Some(current);
    }
}

fn failed(p: Planned, code: i32, message: String) -> SlotCallError {
    SlotCallError {
        plugin: p.plugin,
        contribution: p.handler,
        code,
        message,
    }
}

fn left_out(s: Skipped) -> SlotCallError {
    SlotCallError {
        plugin: s.plugin,
        contribution: s.contribution,
        code: INVALID_PARAMS,
        message: s.message,
    }
}

/// The JSON-RPC code of a failed call, as the server's methods give them.
fn code_of(e: &PluginError) -> i32 {
    match e {
        PluginError::NotFound { .. } => NOT_FOUND,
        PluginError::Remote { code, .. } => i32::try_from(*code).unwrap_or(UNAVAILABLE),
        PluginError::Invalid(_) => INVALID_PARAMS,
        PluginError::Unavailable(_) | PluginError::Timeout(_) | PluginError::Protocol(_) => {
            UNAVAILABLE
        }
    }
}

#[cfg(test)]
#[path = "slot_call_tests.rs"]
mod tests;
