//! The time limit of a handler call, carried from the host to a plugin runner.
//!
//! The runner bounds every request it hands its component: a `tools/call` by
//! [`super::sandbox::RunnerLimits::tool_call_ms`], any other by
//! [`super::sandbox::RunnerLimits::handler_call_ms`] (15 s). A core call that waits longer (the
//! end of a conversation's worktree, a merge, 120 s) would be cut there while the core still
//! waits. So the host writes the limit it waits under into the call's
//! `params._meta["papote/limitMs"]` ([`LIMIT_META`]), for a wasm backend only; the runner takes
//! the key out before the component sees the message ([`take_limit`]) and serves the call under
//! it. A call without the key keeps the runner's default.
//!
//! The limit is also how long the host waits for the answer, counted from its send: the time a
//! call waits its turn in the runner (a component serves one call at a time) is part of it. So
//! a runner does not run a call that waited that long behind others; it answers it at once
//! (`-32005`, `timeout`) and serves the next. It counts the wait on its own clock, from its read
//! of the message, and the key is a length of time, never a date: the two processes' clocks are
//! not compared. Whoever writes the key must therefore wait no longer than it says.
//!
//! The key is the host's alone: the host drops every `papote/…` key of a view's `args` before
//! it writes its own, and a component never reads it.

use serde_json::{Value, json};
use std::time::Duration;

use super::handler_progress::HANDLER_PROGRESS_CAP;

/// The key of `params._meta` that carries the call's limit, in milliseconds.
pub const LIMIT_META: &str = "papote/limitMs";

/// The longest limit the runner accepts: a larger one is served under this. The longest any
/// handler call may run, progress reports included.
pub const LIMIT_MAX: Duration = HANDLER_PROGRESS_CAP;

/// `params` with `_meta["papote/limitMs"]` set to `limit`. A `_meta` that is not an object is
/// replaced; `params` that is not an object is left alone (a handler's always is one).
#[must_use]
pub fn with_limit(mut params: Value, limit: Duration) -> Value {
    let ms = u64::try_from(limit.as_millis()).unwrap_or(u64::MAX);
    if let Some(object) = params.as_object_mut() {
        let meta = object.entry("_meta").or_insert_with(|| json!({}));
        match meta.as_object_mut() {
            Some(meta) => {
                meta.insert(LIMIT_META.into(), ms.into());
            }
            None => *meta = json!({ LIMIT_META: ms }),
        }
    }
    params
}

/// Takes [`LIMIT_META`] out of `message`'s `params._meta` (a whole JSON-RPC message), dropping
/// a `_meta` it leaves empty. `None` when the message had no such key; `Some(None)` when it had
/// one that is not a whole number of milliseconds, which is ignored; else the limit, at most
/// [`LIMIT_MAX`].
pub fn take_limit(message: &mut Value) -> Option<Option<Duration>> {
    let params = message.get_mut("params")?.as_object_mut()?;
    let meta = params.get_mut("_meta")?.as_object_mut()?;
    let raw = meta.remove(LIMIT_META)?;
    if meta.is_empty() {
        params.remove("_meta");
    }
    Some(
        raw.as_u64()
            .map(|ms| Duration::from_millis(ms).min(LIMIT_MAX)),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_limit_goes_in_meta_and_comes_out_whole() {
        let params = with_limit(json!({ "a": 1 }), Duration::from_secs(120));
        assert_eq!(
            params,
            json!({ "a": 1, "_meta": { "papote/limitMs": 120_000 } })
        );
        let mut message = json!({ "jsonrpc": "2.0", "id": 3, "method": "worktree.end",
            "params": params });
        assert_eq!(
            take_limit(&mut message),
            Some(Some(Duration::from_secs(120)))
        );
        // The component gets the params as the caller wrote them.
        assert_eq!(message["params"], json!({ "a": 1 }));
    }

    #[test]
    fn other_meta_keys_stay() {
        let params = with_limit(
            json!({ "_meta": { "progressToken": 7 } }),
            Duration::from_millis(1500),
        );
        let mut message = json!({ "params": params });
        assert_eq!(
            take_limit(&mut message),
            Some(Some(Duration::from_millis(1500)))
        );
        assert_eq!(
            message["params"],
            json!({ "_meta": { "progressToken": 7 } })
        );
        // A `_meta` that is not an object is replaced.
        assert_eq!(
            with_limit(json!({ "_meta": "x" }), Duration::from_secs(1)),
            json!({ "_meta": { "papote/limitMs": 1000 } })
        );
        assert_eq!(with_limit(json!([1]), Duration::from_secs(1)), json!([1]));
    }

    #[test]
    fn no_key_a_bad_one_and_a_huge_one() {
        for mut message in [
            json!({ "params": {} }),
            json!({ "params": { "_meta": {} } }),
            json!({ "params": "x" }),
            json!({ "id": 1 }),
        ] {
            let before = message.clone();
            assert_eq!(take_limit(&mut message), None);
            assert_eq!(message, before, "left alone");
        }
        let mut bad = json!({ "params": { "_meta": { "papote/limitMs": "soon" } } });
        assert_eq!(take_limit(&mut bad), Some(None));
        assert_eq!(bad["params"], json!({}), "taken out all the same");
        let mut huge = json!({ "params": { "_meta": { "papote/limitMs": u64::MAX } } });
        assert_eq!(take_limit(&mut huge), Some(Some(LIMIT_MAX)));
    }
}
