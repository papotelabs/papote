//! The machine's own services are closed to an approved page that is not itself local (review
//! R17; wiki: Browser plugin › Threat model, "what stays closed is the person's network: …
//! other local services").
//!
//! The origin rules let an agent's page reach `localhost`, `127.0.0.1` and `[::1]` on any port,
//! for an agent testing its dev server. A public page the person approved must not: it could
//! fetch Papote's own server, the Vite dev server or any local service, or navigate itself to
//! one and have the agent `read` it. So a request to a local host goes only when the page's
//! top-level document is on a local host itself (any of the three, any port: a dev shell on
//! `localhost:1420` calls its server on `127.0.0.1:8080`).
//!
//! The top-level host is the main frame's committed document ([`TopLevel::committed`], from
//! `Page.frameNavigated`). A navigation of the main frame is judged by where it comes from:
//! the agent's `open` under way ([`TopLevel::opening`], whose URL the rules already checked),
//! else the committed document. So an `open` of a local page reaches it, and a public page (or
//! the redirect of a public `open`) moving the main frame to a local host is refused.

use papote_core::plugin::browser::origin::{LOCAL_HOSTS, url_host};
use std::sync::{Arc, Mutex};

/// Where an agent's page is, as its local requests are judged.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct TopLevel {
    /// The host of the main frame's committed document; `None` for `about:blank`.
    pub(crate) committed: Option<String>,
    /// The host of the agent's `open` under way, which its main-frame navigation (and the
    /// redirects of it) is judged by; `None` between `open`s.
    pub(crate) opening: Option<String>,
}

/// One page's [`TopLevel`], shared by the page (its `open`) and its guards.
pub(crate) type SharedTop = Arc<Mutex<TopLevel>>;

/// The host of `url` as the origin rules compare it ([`url_host`]: lower-case, a trailing dot
/// trimmed, so `localhost.` is local here as it is to the rules); `None` when it has none.
pub(crate) fn host_of(url: &str) -> Option<String> {
    url_host(url)
}

/// Whether `host` is one of the machine's own names the rules open ([`LOCAL_HOSTS`]).
fn is_local(host: Option<&str>) -> bool {
    host.is_some_and(|h| LOCAL_HOSTS.contains(&h))
}

impl TopLevel {
    /// Why a request of the page to `url` is refused for reaching a local host from a page
    /// that is not local; `Ok` for any other request. `navigation`: a main-frame document
    /// request, judged by the `open` under way when there is one.
    pub(crate) fn check(&self, url: &str, navigation: bool) -> Result<(), String> {
        let target = host_of(url);
        if !is_local(target.as_deref()) {
            return Ok(());
        }
        let from = match (navigation, &self.opening) {
            (true, Some(opening)) => Some(opening.as_str()),
            _ => self.committed.as_deref(),
        };
        if is_local(from) {
            return Ok(());
        }
        let host = target.unwrap_or_default();
        Err(match from {
            Some(from) => format!(
                "{host} is this machine: a page on {from} does not reach the machine's own \
                 services; an agent's page reaches {host} only from a page that is itself local \
                 (open it with `open`)"
            ),
            None => format!(
                "{host} is this machine: only a page that is itself local reaches it (open it \
                 with `open`)"
            ),
        })
    }

    /// The main frame committed a document at `url`.
    pub(crate) fn committed(&mut self, url: &str) {
        self.committed = host_of(url);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(committed: Option<&str>, opening: Option<&str>) -> TopLevel {
        TopLevel {
            committed: committed.map(str::to_owned),
            opening: opening.map(str::to_owned),
        }
    }

    #[test]
    fn an_approved_public_page_does_not_reach_the_machine() {
        let page = at(Some("evil.example"), None);
        for url in [
            "http://localhost:8080/system/llm",
            "http://127.0.0.1:1420/",
            "http://[::1]:5173/",
        ] {
            assert!(page.check(url, false).is_err(), "{url}");
            assert!(page.check(url, true).is_err(), "navigating to {url}");
        }
        assert_eq!(page.check("https://cdn.example/x.js", false), Ok(()));
        assert!(at(None, None).check("http://localhost/", false).is_err());
    }

    #[test]
    fn a_local_page_reaches_the_machine_on_any_port_and_name() {
        let page = at(Some("localhost"), None);
        assert_eq!(page.check("http://127.0.0.1:8080/api", false), Ok(()));
        assert_eq!(page.check("http://[::1]:3000/", true), Ok(()));
    }

    #[test]
    fn a_main_frame_navigation_is_judged_by_the_open_under_way() {
        // The agent opens its dev server from a public page: the open goes.
        let opening_local = at(Some("docs.example"), Some("localhost"));
        assert_eq!(opening_local.check("http://localhost:1420/", true), Ok(()));
        // The public page's own requests meanwhile are still its own.
        assert!(
            opening_local
                .check("http://localhost:8080/", false)
                .is_err()
        );
        // A public open redirected to the machine, from a local page: refused.
        let opening_public = at(Some("localhost"), Some("evil.example"));
        assert!(
            opening_public
                .check("http://localhost:8080/system/llm", true)
                .is_err()
        );
    }

    #[test]
    fn a_trailing_dot_names_the_same_machine() {
        // `localhost.` is `localhost` to the origin rules and to the browser: the same here.
        let page = at(Some("evil.example"), None);
        for url in [
            "http://localhost.:8080/system/llm",
            "http://LocalHost.:1420/",
            "http://127.0.0.1.:8080/",
        ] {
            assert!(page.check(url, false).is_err(), "{url}");
            assert!(page.check(url, true).is_err(), "navigating to {url}");
        }
        let mut top = TopLevel::default();
        top.committed("http://localhost.:1420/");
        assert_eq!(top.committed.as_deref(), Some("localhost"));
        assert_eq!(top.check("http://127.0.0.1:8080/api", false), Ok(()));
    }

    #[test]
    fn the_committed_host_follows_the_main_frame() {
        let mut top = TopLevel::default();
        top.committed("HTTP://LocalHost:1420/w/dev");
        assert_eq!(top.committed.as_deref(), Some("localhost"));
        top.committed("about:blank");
        assert_eq!(top.committed, None);
    }
}
