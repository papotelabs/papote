//! Finding the era a server speaks (wiki: External MCP servers › Which era a server speaks;
//! MCP 2026-07-28, Streamable HTTP › Backward Compatibility): `server/discover` in the modern
//! form first, and `initialize` only when the reply is one a legacy server gives.
//!
//! | Reply to `server/discover` | Era |
//! |---|---|
//! | A result | Modern |
//! | `UnsupportedProtocolVersionError` | Modern: a version Papote speaks is tried once; a legacy one it speaks means `initialize`; none fails |
//! | Another modern error (`HeaderMismatch`, a missing capability, a `404` "method not found") | Modern, and a fault of the request: fails |
//! | A `4xx` other than `401`/`403` with no modern error, or a `2xx` with a non-modern error | Legacy: `initialize` |
//! | A timeout, a network error, a `5xx`, a `401`/`403`, anything else | Not decided: fails |

use crate::fault::{Fault, server_words};
use crate::legacy::{LEGACY_VERSIONS, Legacy};
use crate::modern::{MODERN_VERSIONS, Modern};
use crate::rpc::{RpcError, UNSUPPORTED_VERSION, modern_reply};
use papote_core::link::ports::Probe;
use serde_json::Value;

/// What a failed `server/discover` says of the era.
enum Reading {
    /// A modern server answered this error.
    Modern(RpcError),
    /// A legacy server (or one older still) refused a request it does not know.
    Legacy,
    /// Nothing: the server is down, slow, or asks for a sign-in.
    Undecided,
}

/// The server's era, version, name and instructions, found afresh.
pub(crate) async fn find(modern: &Modern, legacy: &Legacy) -> Result<Probe, Fault> {
    let mut version = MODERN_VERSIONS[0];
    let mut retried = false;
    loop {
        let fault = match modern.discover(version).await {
            Ok(probe) => return Ok(probe),
            Err(fault) => fault,
        };
        let error = match reading(&fault) {
            Reading::Legacy => return legacy.initialize().await,
            Reading::Undecided => return Err(fault),
            Reading::Modern(error) if error.code == UNSUPPORTED_VERSION => error,
            Reading::Modern(_) => return Err(fault),
        };
        let supported = supported(&error);
        let other = MODERN_VERSIONS
            .into_iter()
            .find(|v| *v != version && supported.iter().any(|s| s == v));
        match other {
            Some(other) if !retried => {
                retried = true;
                version = other;
            }
            _ if supported
                .iter()
                .any(|s| LEGACY_VERSIONS.contains(&s.as_str())) =>
            {
                return legacy.initialize().await;
            }
            _ => {
                return Err(Fault::Words(format!(
                    "speaks protocol versions Papote does not: {}",
                    server_words(&supported.join(", "))
                )));
            }
        }
    }
}

/// What `fault`, met by `server/discover`, says of the era.
fn reading(fault: &Fault) -> Reading {
    match fault {
        Fault::Status { status, body, .. } if (400..500).contains(status) && *status != 403 => {
            match modern_reply(*status, body.as_ref()) {
                Some(error) => Reading::Modern(error),
                None => Reading::Legacy,
            }
        }
        Fault::Rpc(error) if error.is_modern() => Reading::Modern(error.clone()),
        Fault::Rpc(_) => Reading::Legacy,
        _ => Reading::Undecided,
    }
}

/// The versions an `UnsupportedProtocolVersionError` lists.
fn supported(error: &RpcError) -> Vec<String> {
    error
        .data
        .as_ref()
        .and_then(|d| d.get("supported"))
        .and_then(Value::as_array)
        .map(|list| {
            list.iter()
                .filter_map(Value::as_str)
                .map(str::to_owned)
                .collect()
        })
        .unwrap_or_default()
}
