//! The public IP thread: looks the address up at start and every `publicIpRefreshMinutes`,
//! backing off after a failure ([`crate::public_ip`]), and makes no request while `publicIp` is
//! off. It waits for Papote's settings first (they come with `initialize`), so a `publicIp`
//! turned off is never overridden by the default. A change of settings wakes it
//! ([`Shared::lookup`]) to work its wait out again.
//!
//! The request is Monitor's only one: `GET https://api.ipify.org`, IPv4 only, with a generic
//! User-Agent and nothing else (no cookie, no identifier). It goes through the proxy Papote
//! gives a native backend (`HTTPS_PROXY`, `http://papote:<credential>@127.0.0.1:<port>`), so
//! it shows in the Activity log; without one it connects directly.

use crate::plugin::Shared;
use crate::public_ip::{parse_answer, proxy_url, scrub};
use std::net::Ipv4Addr;
use std::time::Duration;
use ureq::{Agent, Proxy};

/// The one URL Monitor asks (plugin.json's `permissions.network`).
const URL: &str = "https://api.ipify.org";
/// The whole request's time limit.
const TIMEOUT: Duration = Duration::from_secs(15);
/// The longest answer read: an IPv4 address is at most 15 characters.
const MAX_ANSWER: u64 = 64;
/// The User-Agent: names no one.
const USER_AGENT: &str = "papote-monitor";

/// Looks up forever; `unix_now` gives the time, `fetch` makes the request.
pub fn look_up_forever(
    shared: &Shared,
    unix_now: fn() -> u64,
    fetch: fn() -> Result<Ipv4Addr, String>,
) {
    let mut st = shared.lock();
    loop {
        let on = st.settings_known && st.config.public_ip;
        let next = st.public_ip.next(on, st.config.public_ip_refresh());
        let now = unix_now();
        let wait = match next {
            None => None,
            Some(due) if due <= now => {
                drop(st);
                let outcome = fetch();
                if let Err(why) = &outcome {
                    eprintln!("monitor: cannot look the public IP up: {why}");
                }
                st = shared.lock();
                st.public_ip.record(outcome, unix_now());
                continue;
            }
            Some(due) => Some(Duration::from_secs(due - now)),
        };
        st = match wait {
            Some(left) => match shared.lookup.wait_timeout(st, left) {
                Ok((st, _)) => st,
                Err(poisoned) => poisoned.into_inner().0,
            },
            None => shared
                .lookup
                .wait(st)
                .unwrap_or_else(|poisoned| poisoned.into_inner()),
        };
    }
}

/// The public IP, asked of api.ipify.org now.
pub fn fetch() -> Result<Ipv4Addr, String> {
    let proxy = match proxy_url(|name| std::env::var(name).ok()) {
        Some(url) => {
            Some(Proxy::new(&url).map_err(|_| "the proxy variable is not a URL".to_owned())?)
        }
        None => None,
    };
    let password = proxy.as_ref().and_then(|p| p.password()).map(str::to_owned);
    let agent: Agent = Agent::config_builder()
        .proxy(proxy)
        .https_only(true)
        .max_redirects(0)
        .timeout_global(Some(TIMEOUT))
        .user_agent(USER_AGENT)
        .build()
        .into();
    let ask = || -> Result<String, ureq::Error> {
        agent
            .get(URL)
            .call()?
            .body_mut()
            .with_config()
            .limit(MAX_ANSWER)
            .read_to_string()
    };
    let body = ask().map_err(|e| scrub(&e.to_string(), password.as_deref()))?;
    parse_answer(&body)
}

#[cfg(test)]
mod tests {
    /// The real request and the real interfaces: `cargo test -- --ignored live`.
    #[test]
    #[ignore = "reaches api.ipify.org"]
    fn live_lookup_and_lan() {
        let ip = super::fetch();
        eprintln!("public IP: {ip:?}; LAN: {:?}", crate::lan::read());
        assert!(ip.is_ok());
    }
}
