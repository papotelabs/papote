//! The pinned dial of a link (wiki: External MCP servers › Network rules 2 to 5): the HTTP
//! client resolves the server's name itself and connects only to an address the link's rule
//! judged (public, or the one address the person confirmed, never link-local). The dial is
//! `papote-oauth`'s ([`papote_oauth::pinned`]), shared with the OAuth flow; this module gives
//! its errors as the client's [`Fault`]s.

use crate::fault::Fault;
use crate::limits::Limits;
use std::net::IpAddr;

/// The HTTP client of a link whose confirmed local address is `confirmed`.
pub(crate) fn http_client(
    confirmed: Option<IpAddr>,
    limits: &Limits,
) -> Result<reqwest::Client, Fault> {
    Ok(papote_oauth::pinned::http_client(
        confirmed,
        limits.connect,
    )?)
}

/// The fault a failed `send` is: the address rules' refusal when they refused (an address the
/// person may confirm apart), else the network's deepest words.
pub(crate) fn send_fault(error: &reqwest::Error) -> Fault {
    papote_oauth::pinned::send_fault(error).into()
}
