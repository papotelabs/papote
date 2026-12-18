//! The account references of a component's request (design: Connected accounts › 5.4): a header
//! value `account:<provider>/<key>`, alone or after a scheme word (`Bearer`), which the runner
//! swaps for the account's access token once every rule holds ([`crate::network`]):
//! - TLS, never in clear, not even to loopback; the host exactly one of the provider's API
//!   hosts, on 443: checked here, before any card or token, on each hop (the SDK makes each
//!   redirect a new request, and drops the reference on a hop to another origin);
//! - the account granted to the plugin in its workspace: checked by the core from the record
//!   when it answers `account.token`, the grant asked for when it lacks
//!   ([`crate::broker::Broker::account_token`]);
//! - the token's header marked sensitive, the token in no report and no error.
//!
//! The grant implies reaching the API host for such a request only ([`implied_entry`]): any
//! other request to it still needs a `network:` item.

use papote_core::plugin::accounts::{AccountReference, AccountRefusal};
use papote_core::plugin::sandbox::{NetworkEntry, NetworkScheme};
use papote_core::plugin::secrets::{ACCOUNT_REFERENCE_PREFIX, header_reference};

/// The account reference `text` (a header value) holds, split as [`header_reference`] does:
/// the words kept, and the reference. `None` for a value that is no account reference.
pub fn account_reference(text: &str) -> Option<(&str, &str)> {
    header_reference(text).filter(|(_, r)| r.starts_with(ACCOUNT_REFERENCE_PREFIX))
}

/// The accounts the headers of a request refer to, each once, in order.
///
/// # Errors
/// The refusal of a reference that names no account of a provider Papote has: the request
/// is refused whole, nothing asked.
pub fn account_references(
    headers: &hyper::HeaderMap,
) -> Result<Vec<AccountReference>, AccountRefusal> {
    let mut found: Vec<AccountReference> = Vec::new();
    for value in headers.values() {
        let Some((_, reference)) = value.to_str().ok().and_then(account_reference) else {
            continue;
        };
        let reference = AccountReference::parse(reference)?;
        if !found.contains(&reference) {
            found.push(reference);
        }
    }
    Ok(found)
}

/// Checks every one of `accounts` may be sent to `host`:`port` (over TLS when `tls`).
///
/// # Errors
/// The first refusal, which says that nothing was sent.
pub fn check_hosts(
    accounts: &[AccountReference],
    tls: bool,
    host: &str,
    port: u16,
) -> Result<(), AccountRefusal> {
    accounts
        .iter()
        .try_for_each(|a| a.check_host(tls, host, port))
}

/// The entry an account grant implies for a request carrying its reference to `host`, one of
/// the provider's API hosts already checked: `https://<host>` on 443, nothing else.
pub fn implied_entry(host: &str) -> NetworkEntry {
    let bare = host.strip_suffix('.').unwrap_or(host);
    NetworkEntry {
        scheme: NetworkScheme::Https,
        host: bare.to_ascii_lowercase(),
        port: 443,
        except: Vec::new(),
    }
}

/// What a report of a request that used `accounts` says of them: `with the account
/// google/me@gmail.com`; `None` when it used none.
pub fn report_words(accounts: &[AccountReference]) -> Option<String> {
    match accounts {
        [] => None,
        [one] => Some(format!("with the account {}", one.target())),
        many => {
            let names: Vec<&str> = many.iter().map(AccountReference::target).collect();
            Some(format!("with the accounts {}", names.join(", ")))
        }
    }
}
