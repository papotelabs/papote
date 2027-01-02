//! View relays (wiki: Plugin system › Runtime, View relays): the calls a plugin answers only by
//! relaying one `browser.*` request to Papote, its params the call's own. A plugin lists them
//! ([`crate::Plugin::relays`]) and the SDK says so in its `initialize` answer, under
//! `result._meta["papote/relays"]`; the runner then answers those calls itself, beside the
//! component, so they never wait behind a long call the component serves (an agent's
//! `wait_for`). Papote checks a relayed request exactly as one the component makes while
//! serving that call: who made the call, the grant. A runner that knows no relays hands the
//! calls to the component, which must still answer them.
//!
//! What a relayed call is answered, the runner writes:
//! - params: only the listed `keys`, a `null` as absent, a missing `required` one refused
//!   (`-32602`, `"<method>: <key> is required"`), any other key but `_meta` refused (`-32602`,
//!   `"<method>: unknown parameter <key>"`), params that are not an object refused; the `with`
//!   values are added (a key of both is the call's);
//! - Papote's answer as the `result`; its refusal as `-32002` with its words.

use serde_json::{Map, Value, json};

/// The key of the `initialize` answer's `_meta` that lists the relays.
pub const RELAYS_META: &str = "papote/relays";

/// One call the runner may answer by relaying a request to Papote.
#[derive(Debug, Clone, PartialEq)]
pub struct Relay {
    method: String,
    request: String,
    keys: Vec<String>,
    required: Vec<String>,
    with: Map<String, Value>,
}

impl Relay {
    /// The call `method` (a view's handler, such as `page.tabs`), answered by the `browser.*`
    /// `request` with no params of its own yet.
    pub fn new(method: &str, request: &str) -> Self {
        Self {
            method: method.to_owned(),
            request: request.to_owned(),
            keys: Vec::new(),
            required: Vec::new(),
            with: Map::new(),
        }
    }

    /// The params the call may pass on.
    pub fn keys(mut self, keys: &[&str]) -> Self {
        self.keys.extend(keys.iter().map(|k| (*k).to_owned()));
        self
    }

    /// The params, among its keys, the call must have.
    pub fn required(mut self, keys: &[&str]) -> Self {
        self.required.extend(keys.iter().map(|k| (*k).to_owned()));
        self
    }

    /// A param the request always carries (`v`, the family's version).
    pub fn with(mut self, key: &str, value: Value) -> Self {
        self.with.insert(key.to_owned(), value);
        self
    }

    /// The relay as the runner reads it.
    pub fn to_json(&self) -> Value {
        json!({
            "method": self.method, "request": self.request, "keys": self.keys,
            "required": self.required, "with": self.with,
        })
    }
}

/// `result` of `initialize` with `relays` listed in its `_meta`; as it was when there are none.
pub(crate) fn listed(mut result: Value, relays: &[Relay]) -> Value {
    if relays.is_empty() {
        return result;
    }
    let list: Vec<Value> = relays.iter().map(Relay::to_json).collect();
    result["_meta"] = json!({ RELAYS_META: list });
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_relay_is_written_as_the_runner_reads_it() {
        let relay = Relay::new("page.unshare", "browser.unshare")
            .keys(&["tab", "conversation"])
            .required(&["tab"])
            .with("v", json!(1));
        assert_eq!(
            relay.to_json(),
            json!({ "method": "page.unshare", "request": "browser.unshare",
                "keys": ["tab", "conversation"], "required": ["tab"], "with": { "v": 1 } })
        );
        let result = json!({ "protocolVersion": "x" });
        assert_eq!(listed(result.clone(), &[]), result);
        let listed = listed(result, &[relay]);
        assert_eq!(listed["_meta"][RELAYS_META][0]["method"], "page.unshare");
        assert_eq!(listed["protocolVersion"], "x");
    }
}
