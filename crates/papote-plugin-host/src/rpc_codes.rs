//! The JSON-RPC error codes the host answers a plugin process's requests with. One list, so
//! the answerers (`requests*`, `process_owners`, the client's reader) never disagree on them.

/// JSON-RPC: invalid params.
pub(crate) const INVALID_PARAMS: i64 = -32602;
/// JSON-RPC: no such method.
pub(crate) const NO_METHOD: i64 = -32601;
/// The core refused, or could not give, what was asked (Papote's "not available").
pub(crate) const REFUSED: i64 = -32001;
