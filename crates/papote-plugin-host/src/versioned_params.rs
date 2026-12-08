//! The params of a request family served at one API version (`terminal.*`, `run.*`): each
//! struct holds the request's `"v"`, read strictly (`deny_unknown_fields`), and a version other
//! than the one served is refused. One reader for every family, so they refuse alike.

use crate::rpc_codes::INVALID_PARAMS;
use serde::de::DeserializeOwned;
use serde_json::Value;

/// A request's `"v"`.
pub(crate) trait Versioned {
    fn version(&self) -> Option<u64>;
}

/// `params` of `method` read as `T`, refusing an unknown field and a version other than
/// `served` (`-32602`). No `"v"` is the version served.
pub(crate) fn parse_at<T: DeserializeOwned + Versioned>(
    served: u64,
    method: &str,
    params: Value,
) -> Result<T, (i64, String)> {
    let parsed: T =
        serde_json::from_value(params).map_err(|e| (INVALID_PARAMS, format!("{method}: {e}")))?;
    match parsed.version() {
        None => Ok(parsed),
        Some(v) if v == served => Ok(parsed),
        Some(v) => Err((
            INVALID_PARAMS,
            format!("{method}: version {v} is not served; this Papote serves {served}"),
        )),
    }
}

/// Implements [`Versioned`] for params structs holding a `v: Option<u64>`.
macro_rules! versioned {
    ($($t:ty),*) => {$(impl $crate::versioned_params::Versioned for $t { fn version(&self) -> Option<u64> { self.v } })*};
}
pub(crate) use versioned;
