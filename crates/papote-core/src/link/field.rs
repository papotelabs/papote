//! The form field a refused link value belongs to, so the shell marks that field instead of
//! guessing it from the words of the error.

use serde::{Deserialize, Serialize};
use ts_rs::TS;

/// A field of the link form (and of the `link-mcp` card's) that a rule refused. Serialized as
/// the field's own name in the params (`headerName`, `callTimeoutSeconds`), `tools` being the
/// ticked tools and `secret` the token or header value typed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum LinkField {
    /// The link's id.
    Id,
    /// Its name.
    Name,
    /// Its address.
    Url,
    /// The custom header's name.
    HeaderName,
    /// The OAuth client id typed (**Advanced**).
    ClientId,
    /// The token or header value typed.
    Secret,
    /// The confirmed local address.
    LocalAddress,
    /// The call time limit.
    CallTimeoutSeconds,
    /// The tools ticked.
    Tools,
}
