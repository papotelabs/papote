//! The modern era (wiki: External MCP servers › Modern requests; MCP 2026-07-28, Streamable
//! HTTP): no handshake and no session. Every request carries its version, Papote's identity and
//! capabilities in `params._meta`, and mirrors them in headers: `MCP-Protocol-Version`,
//! `Mcp-Method`, `Mcp-Name` for a call, and an `Mcp-Param-<name>` for each parameter the tool's
//! schema marks with `x-mcp-header`.
//!
//! - A result asking for input (`resultType: "input_required"`) fails: Papote declared no
//!   sampling, roots or elicitation.
//! - A `4xx` with no modern error, or an `UnsupportedProtocolVersionError`, is the other era's
//!   reply ([`Fault::OtherEra`]): the caller probes again.
//! - A `HeaderMismatch` to a call marks the tool list to be read again; the call is not
//!   repeated.
//! - Cancel: dropping the future closes the response, which the spec makes the cancellation;
//!   no `notifications/cancelled` is sent.

use crate::conn::{Conn, within};
use crate::fault::{Fault, server_words};
use crate::rpc::{
    CLIENT_NAME, CLIENT_VERSION, Incoming, RpcError, UNSUPPORTED_VERSION, incoming, modern_reply,
    request,
};
use crate::transport::add_header;
use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use papote_core::link::mcp_header::{header_params, header_value};
use papote_core::link::ports::Probe;
use papote_core::link::record::{Era, LinkProtocol};
use reqwest::header::HeaderMap;
use serde_json::{Value, json};
use std::sync::Arc;
use std::time::Duration;

/// The stateless revisions Papote speaks, newest first.
pub(crate) const MODERN_VERSIONS: [&str; 1] = ["2026-07-28"];

/// What a result that asks Papote for input fails with.
const INPUT_REQUIRED: &str = "the server asked for input Papote cannot give";
/// The spec's `HeaderMismatch`.
const HEADER_MISMATCH: i64 = -32020;
/// The prefix and suffix of a header value sent in base64.
const SENTINEL: (&str, &str) = ("=?base64?", "?=");

/// One link's modern-era requests. It keeps nothing between them.
pub(crate) struct Modern {
    conn: Arc<Conn>,
}

impl Modern {
    /// Requests over `conn`.
    pub(crate) fn new(conn: Arc<Conn>) -> Self {
        Self { conn }
    }

    /// `server/discover` in `version`: the version both speak (the newest of the server's
    /// `supportedVersions` Papote speaks, else `version`), the server's name and instructions.
    /// A failure is the raw fault, for the probe to read the era from.
    pub(crate) async fn discover(&self, version: &str) -> Result<Probe, Fault> {
        let asked = self.exchange(version, "server/discover", json!({}), HeaderMap::new());
        let result = within(self.conn.limits.exchange, asked).await?;
        let supported: Vec<&str> = result
            .get("supportedVersions")
            .and_then(Value::as_array)
            .map(|list| list.iter().filter_map(Value::as_str).collect())
            .unwrap_or_default();
        let agreed = MODERN_VERSIONS
            .into_iter()
            .find(|v| supported.contains(v))
            .unwrap_or(version);
        let text = |key: &str| {
            result
                .pointer(key)
                .and_then(Value::as_str)
                .map(str::to_owned)
        };
        Ok(Probe {
            protocol: LinkProtocol {
                era: Era::Modern,
                version: agreed.to_owned(),
            },
            server_name: text("/_meta/io.modelcontextprotocol~1serverInfo/name"),
            instructions: text("/instructions"),
        })
    }

    /// One page of `tools/list` from `cursor`, in `version`.
    pub(crate) async fn list_tools(
        &self,
        version: &str,
        cursor: Option<&str>,
    ) -> Result<Value, Fault> {
        let params = cursor.map_or_else(|| json!({}), |c| json!({ "cursor": c }));
        let page = self.exchange(version, "tools/list", params, HeaderMap::new());
        within(self.conn.limits.exchange, page)
            .await
            .map_err(other_era)
    }

    /// `tools/call` of `tool` with `input`, in `version`, within `limit` once a call's turn
    /// came. `schema`, the tool's `inputSchema` as last listed, names the parameters mirrored
    /// into headers. Never repeated.
    pub(crate) async fn call_tool(
        &self,
        version: &str,
        tool: &str,
        input: &Value,
        schema: Option<&Value>,
        limit: Duration,
    ) -> Result<Value, Fault> {
        let headers = call_headers(tool, input, schema)?;
        let _turn = self
            .conn
            .calls
            .acquire()
            .await
            .map_err(|_| Fault::Words("the link is closing".into()))?;
        let params = json!({ "name": tool, "arguments": input });
        let called = self.exchange(version, "tools/call", params, headers);
        match within(limit, called).await.map_err(other_era) {
            Err(fault) if mismatched_headers(&fault) => {
                self.conn.list_changed();
                Err(Fault::Words(format!(
                    "{}; Papote reads the server's tool list again, and the call was not \
                     repeated",
                    fault.into_link_error()
                )))
            }
            other => other,
        }
    }

    /// Sends `method` with `params` in `version`, with the era's metadata and `headers`, and
    /// reads its answer, which must be complete.
    async fn exchange(
        &self,
        version: &str,
        method: &str,
        mut params: Value,
        mut headers: HeaderMap,
    ) -> Result<Value, Fault> {
        if let Some(params) = params.as_object_mut() {
            params.insert("_meta".into(), meta(version));
        }
        add_header(&mut headers, "mcp-protocol-version", version)?;
        add_header(&mut headers, "mcp-method", &header_text(method))?;
        let id = self.conn.next_id();
        let reply = self
            .conn
            .transport
            .post(&request(id, method, params), headers)
            .await?;
        let conn = self.conn.clone();
        // The server may not send requests on a reply in this era, and the client may not answer
        // one: only a list change is heard, the rest (progress, log lines) is let go.
        let mut heard = move |message: Value| {
            if let Incoming::Notification { method } = incoming(&message)
                && method == "notifications/tools/list_changed"
            {
                conn.list_changed();
            }
        };
        complete(reply.response(id, &mut heard).await?)
    }
}

/// The `_meta` every modern request carries.
fn meta(version: &str) -> Value {
    json!({
        "io.modelcontextprotocol/protocolVersion": version,
        "io.modelcontextprotocol/clientInfo": { "name": CLIENT_NAME, "version": CLIENT_VERSION },
        "io.modelcontextprotocol/clientCapabilities": {},
    })
}

/// A call's own headers: `Mcp-Name`, and `Mcp-Param-<name>` for each marked parameter `input`
/// gives a value. A schema whose marks break the rules, or a value that cannot be mirrored,
/// fails the call before it is sent.
fn call_headers(tool: &str, input: &Value, schema: Option<&Value>) -> Result<HeaderMap, Fault> {
    let mut headers = HeaderMap::new();
    add_header(&mut headers, "mcp-name", &header_text(tool))?;
    let params = match schema {
        Some(schema) => header_params(schema)
            .map_err(|why| Fault::Words(format!("tool {tool:?} cannot be called: {why}")))?,
        None => Vec::new(),
    };
    for param in params {
        let value = header_value(&param, input).map_err(Fault::Words)?;
        if let Some(value) = value {
            let name = format!("Mcp-Param-{}", param.name);
            add_header(&mut headers, &name, &header_text(&value))?;
        }
    }
    Ok(headers)
}

/// `value` as a header carries it: as it is when it is plain visible ASCII and spaces, with no
/// space at either end and not shaped like the sentinel; else the base64 of its UTF-8 between
/// the sentinel's markers.
pub(crate) fn header_text(value: &str) -> String {
    let (start, end) = SENTINEL;
    let plain = value.bytes().all(|b| (0x20..=0x7e).contains(&b))
        && !value.starts_with(' ')
        && !value.ends_with(' ')
        && (!value.starts_with(start) || !value.ends_with(end));
    if plain {
        value.to_owned()
    } else {
        format!("{start}{}{end}", STANDARD.encode(value))
    }
}

/// A modern request's reply that only the other era gives, or that says the version spoken is
/// no longer the server's: [`Fault::OtherEra`], so the caller probes again. A `401` or `403`
/// says nothing of the era.
fn other_era(fault: Fault) -> Fault {
    match &fault {
        Fault::Status { status, body, .. } if (400..500).contains(status) && *status != 403 => {
            match modern_reply(*status, body.as_ref()) {
                Some(error) if error.code != UNSUPPORTED_VERSION => fault,
                _ => Fault::OtherEra(Box::new(fault)),
            }
        }
        Fault::Rpc(RpcError { code, .. }) if *code == UNSUPPORTED_VERSION => {
            Fault::OtherEra(Box::new(fault))
        }
        _ => fault,
    }
}

/// Whether the server refused the call's headers (`HeaderMismatch`).
fn mismatched_headers(fault: &Fault) -> bool {
    match fault {
        Fault::Status { status, body, .. } => {
            modern_reply(*status, body.as_ref()).is_some_and(|e| e.code == HEADER_MISMATCH)
        }
        Fault::Rpc(error) => error.code == HEADER_MISMATCH,
        _ => false,
    }
}

/// `result` when it is complete (a `resultType` absent, as an older server writes it, or
/// `complete`).
fn complete(result: Value) -> Result<Value, Fault> {
    match result.get("resultType").and_then(Value::as_str) {
        None | Some("complete") => Ok(result),
        Some("input_required") => Err(Fault::Words(INPUT_REQUIRED.into())),
        Some(other) => Err(Fault::Invalid(format!(
            "a result of type {:?}",
            server_words(other)
        ))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn header_values_are_sent_plain_or_in_base64() {
        assert_eq!(header_text("us-west1"), "us-west1");
        assert_eq!(header_text("a b"), "a b");
        assert_eq!(
            header_text("Hello, 世界"),
            "=?base64?SGVsbG8sIOS4lueVjA==?="
        );
        assert_eq!(header_text(" padded "), "=?base64?IHBhZGRlZCA=?=");
        assert_eq!(header_text("line1\nline2"), "=?base64?bGluZTEKbGluZTI=?=");
        assert_eq!(
            header_text("=?base64?literal?="),
            "=?base64?PT9iYXNlNjQ/bGl0ZXJhbD89?="
        );
    }

    #[test]
    fn only_a_complete_result_is_taken() {
        assert!(complete(json!({ "content": [] })).is_ok());
        assert!(complete(json!({ "resultType": "complete" })).is_ok());
        let asked = complete(json!({ "resultType": "input_required", "inputRequests": {} }));
        let words = asked.unwrap_err().into_link_error().to_string();
        assert_eq!(words, INPUT_REQUIRED);
        assert!(complete(json!({ "resultType": "task" })).is_err());
    }
}
