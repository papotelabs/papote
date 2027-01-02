//! The names an agent's page reaches, resolved before its requests go (wiki: Browser plugin ›
//! The page's own requests; review R17).
//!
//! The origin rules judge a URL by its text, and a public name can still lead to the person's
//! network (`10.0.0.1.nip.io`, a name pointed at `169.254.169.254`). So the guard and the
//! agent's `open` resolve the name the rules name ([`PageAccess::name_to_resolve`]) and judge
//! the addresses with the `_resolved` checks of `papote-core`.
//!
//! - **Fail closed.** A name that does not resolve in time, or not at all, is refused: an
//!   address that cannot be checked is not reached ("nothing would be reached" by the core's
//!   rule, and a slow answer is how a rebinding name would get past).
//! - **Cached** for [`TTL`], at most [`MAX_CACHED`] names, so a page of a hundred images on one
//!   CDN costs one lookup.
//! - **Known gap:** Chromium resolves the name again itself when it connects. A name whose
//!   answer changes between the two lookups (DNS rebinding with a short TTL) gets past this
//!   check; the engine has no per-request way to pin the address it connects to. The engine's
//!   own Local Network Access then refuses it for a sub-resource, a frame or a socket of a
//!   page from a public address, judged by the address it connects to ([`crate::guard`];
//!   measured on Chrome and Edge 159). It stays open for a top-level load (the page moving
//!   itself, a window it opens): measured, a public page's move to a name rebound to
//!   `127.0.0.1` reached it. Accepted for now: the rebinding needs a name of the attacker's
//!   answering twice within the 60 s the guard trusts it, and the agent to then read the
//!   page. What would close it is a proxy that connects to the address it checked
//!   (`launch.rs` takes one), at the cost of the person's own tabs, which share the engine.

use papote_core::plugin::browser::PageAccess;
use std::collections::HashMap;
use std::future::Future;
use std::net::IpAddr;
use std::pin::Pin;
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::time::Instant;

/// How long a name's addresses are trusted once looked up.
pub(crate) const TTL: Duration = Duration::from_secs(60);
/// How long one lookup may take before the name is refused.
pub(crate) const LOOKUP_TIMEOUT: Duration = Duration::from_secs(5);
/// The most names kept; the cache starts again when full.
pub(crate) const MAX_CACHED: usize = 1024;

/// A name lookup: the addresses of a name, or why there are none. The OS's by default
/// ([`system_lookup`]); tests give their own.
pub type Lookup = Arc<
    dyn Fn(String) -> Pin<Box<dyn Future<Output = Result<Vec<IpAddr>, String>> + Send>>
        + Send
        + Sync,
>;

/// The OS's name lookup (`getaddrinfo` through tokio), the one Chromium uses too unless a proxy
/// or its secure DNS resolves for it.
pub fn system_lookup() -> Lookup {
    Arc::new(|name: String| {
        Box::pin(async move {
            tokio::net::lookup_host((name.as_str(), 0))
                .await
                .map(|found| found.map(|a| a.ip()).collect())
                .map_err(|e| e.to_string())
        })
    })
}

/// The names looked up: when, and what came of it.
type Cache = HashMap<String, (Instant, Result<Vec<IpAddr>, String>)>;

/// Resolves names with a timeout and a cache. Cheap to clone; clones share the cache.
#[derive(Clone)]
pub(crate) struct Resolver {
    lookup: Lookup,
    timeout: Duration,
    cache: Arc<Mutex<Cache>>,
}

impl std::fmt::Debug for Resolver {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Resolver").finish_non_exhaustive()
    }
}

impl Resolver {
    /// A resolver over `lookup`.
    pub(crate) fn new(lookup: Lookup) -> Self {
        Self::with_timeout(lookup, LOOKUP_TIMEOUT)
    }

    fn with_timeout(lookup: Lookup, timeout: Duration) -> Self {
        Self {
            lookup,
            timeout,
            cache: Arc::default(),
        }
    }

    /// The addresses of `name`; why there are none when it did not resolve, or not in time.
    pub(crate) async fn resolve(&self, name: &str) -> Result<Vec<IpAddr>, String> {
        if let Some((at, found)) = crate::page::lock(&self.cache).get(name)
            && at.elapsed() < TTL
        {
            return found.clone();
        }
        let found = match tokio::time::timeout(self.timeout, (self.lookup)(name.to_owned())).await {
            Ok(Ok(addresses)) if addresses.is_empty() => Err("it has no address".to_owned()),
            Ok(found) => found,
            Err(_) => Err(format!("no answer within {} s", self.timeout.as_secs_f32())),
        };
        let mut cache = crate::page::lock(&self.cache);
        if cache.len() >= MAX_CACHED {
            cache.clear();
        }
        cache.insert(name.to_owned(), (Instant::now(), found.clone()));
        found
    }

    /// Whether a request of a page with `access` to `url` may go: the rules on the URL's text,
    /// then on the addresses of its name when the rules name one to resolve.
    pub(crate) async fn check_request(&self, access: &PageAccess, url: &str) -> Result<(), String> {
        let Some(name) = access.name_to_resolve(url) else {
            return access.check_request(url);
        };
        access.check_request(url)?;
        let addresses = self
            .resolve(&name)
            .await
            .map_err(|e| unresolved(&name, &e))?;
        access.check_request_resolved(url, &addresses)
    }
}

/// Why a name that did not resolve is refused.
pub(crate) fn unresolved(name: &str, why: &str) -> String {
    format!(
        "{name} could not be resolved ({why}): an agent's page reaches a name only once its \
         addresses are known not to be of the person's network"
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use papote_core::plugin::browser::OriginRules;
    use std::sync::atomic::{AtomicUsize, Ordering};

    /// A lookup answering from `table`, counting its calls; a name not in it does not resolve.
    fn fake(table: &[(&str, &str)], calls: Arc<AtomicUsize>) -> Lookup {
        let table: HashMap<String, IpAddr> = table
            .iter()
            .map(|(n, a)| ((*n).to_owned(), a.parse().expect("an address")))
            .collect();
        Arc::new(move |name: String| {
            calls.fetch_add(1, Ordering::SeqCst);
            let found = table
                .get(&name)
                .map(|a| vec![*a])
                .ok_or_else(|| "no such name".to_owned());
            Box::pin(async move { found })
        })
    }

    fn agent() -> PageAccess {
        PageAccess::Limited(OriginRules::default())
    }

    #[tokio::test]
    async fn a_public_name_resolving_to_a_private_address_is_refused() {
        let calls = Arc::new(AtomicUsize::new(0));
        let resolver = Resolver::new(fake(
            &[
                ("10.0.0.1.nip.io", "10.0.0.1"),
                ("169.254.169.254.nip.io", "169.254.169.254"),
                ("cdn.example.com", "93.184.215.14"),
            ],
            calls.clone(),
        ));
        for url in [
            "http://10.0.0.1.nip.io/",
            "http://169.254.169.254.nip.io/latest/meta-data/",
        ] {
            let refused = resolver.check_request(&agent(), url).await;
            assert!(
                matches!(&refused, Err(why) if why.contains("resolves to")),
                "{url}: {refused:?}"
            );
        }
        assert_eq!(
            resolver
                .check_request(&agent(), "https://cdn.example.com/a.js")
                .await,
            Ok(())
        );
        // Each name looked up once, then from the cache.
        resolver
            .check_request(&agent(), "https://cdn.example.com/b.js")
            .await
            .expect("cached and public");
        assert_eq!(calls.load(Ordering::SeqCst), 3);
    }

    #[tokio::test]
    async fn a_name_that_does_not_resolve_or_not_in_time_is_refused() {
        let calls = Arc::new(AtomicUsize::new(0));
        let resolver = Resolver::new(fake(&[], calls));
        let refused = resolver
            .check_request(&agent(), "https://nowhere.example/")
            .await;
        assert!(
            matches!(&refused, Err(why) if why.contains("could not be resolved")),
            "{refused:?}"
        );
        let slow: Lookup = Arc::new(|_| {
            Box::pin(async {
                tokio::time::sleep(Duration::from_secs(3600)).await;
                Ok(Vec::new())
            })
        });
        let resolver = Resolver::with_timeout(slow, Duration::from_millis(20));
        let refused = resolver
            .check_request(&agent(), "https://slow.example/")
            .await;
        assert!(
            matches!(&refused, Err(why) if why.contains("no answer within")),
            "{refused:?}"
        );
    }

    #[tokio::test]
    async fn local_and_written_addresses_and_the_persons_page_are_not_looked_up() {
        let calls = Arc::new(AtomicUsize::new(0));
        let resolver = Resolver::new(fake(&[], calls.clone()));
        for url in [
            "http://localhost:5173/",
            "http://127.0.0.1/",
            "data:text/plain,x",
        ] {
            assert_eq!(resolver.check_request(&agent(), url).await, Ok(()), "{url}");
        }
        assert!(
            resolver
                .check_request(&agent(), "http://10.0.0.1/")
                .await
                .is_err()
        );
        assert_eq!(
            resolver
                .check_request(&PageAccess::Unrestricted, "http://10.0.0.1.nip.io/")
                .await,
            Ok(())
        );
        assert_eq!(calls.load(Ordering::SeqCst), 0);
    }
}
