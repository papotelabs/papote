//! The Papote catalogue this build trusts (wiki: Updates and distribution › The Papote
//! catalogue source): its addresses, and its `root.json`, embedded from
//! `PAPOTE_CATALOGUE_ROOT` by `build.rs`. A build with neither shows the catalogue "not
//! configured" and fetches nothing.
//!
//! **Addresses:** the release repositories, which hold the plugins too, the same list as the
//! app's updater ([`papote_core::release_repositories`]): `crates/release-repositories.json` in
//! a release build, tried in order as mirrors ([`crate::catalogue_mirrors`]), replaced by
//! `PAPOTE_RELEASE_URL`'s one address when the build sets it. A **debug build** reads no list:
//! without the override it has no catalogue, so a dev server never browses the real one.
//! A debug build may replace the address and root with `--catalogue-url` and
//! `--catalogue-root`, to test against a local repository.

use papote_core::plugin::sources_view::CatalogueConfig;
use papote_core::release_repositories::{self, RepositoryError};

/// The root `build.rs` copied from `PAPOTE_CATALOGUE_ROOT`; empty when there was none.
const EMBEDDED_ROOT: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/catalogue-root.json"));

/// The catalogue: `url` and `root` when given (a debug build's flags), else what the build
/// embedded. Blank values count as none.
pub fn catalogue(url: Option<String>, root: Option<Vec<u8>>) -> CatalogueConfig {
    let override_url = url
        .as_deref()
        .filter(|u| !u.trim().is_empty())
        .or(option_env!("PAPOTE_RELEASE_URL"));
    let list = release_repositories::list_for_build(cfg!(debug_assertions));
    let root = root
        .or_else(|| Some(EMBEDDED_ROOT.to_vec()))
        .filter(|r| !r.is_empty());
    CatalogueConfig {
        addresses: addresses(override_url, list),
        root,
    }
}

/// The vetted addresses of `override_url` or `list`; none, said on stderr, when one is bad
/// (the catalogue's row then says it has no address).
fn addresses(override_url: Option<&str>, list: Option<&str>) -> Vec<String> {
    match release_repositories::repositories(override_url, list) {
        Ok(addresses) => addresses,
        Err(RepositoryError::NoRepository) => Vec::new(),
        Err(e) => {
            eprintln!("papote-server: the Papote catalogue has no address: {e}");
            Vec::new()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use papote_core::release_repositories::REPOSITORIES_FILE;

    const LIST: &str = r#"{ "repositories": ["https://a.test/releases", "https://b.test/r/"] }"#;

    #[test]
    fn given_values_replace_the_builds_and_blank_ones_count_as_none() {
        let c = catalogue(Some("https://x.example/repo/".into()), Some(b"{}".to_vec()));
        assert_eq!(c.addresses, vec!["https://x.example/repo".to_string()]);
        assert_eq!(c.root.as_deref(), Some(&b"{}"[..]));
        assert_eq!(c.not_configured(), None);
        if option_env!("PAPOTE_RELEASE_URL").is_none() && cfg!(debug_assertions) {
            assert!(catalogue(Some(" ".into()), None).addresses.is_empty());
        }
    }

    #[test]
    fn the_list_is_read_in_order_and_the_override_replaces_it() {
        assert_eq!(
            addresses(None, Some(LIST)),
            vec![
                "https://a.test/releases".to_string(),
                "https://b.test/r".to_string()
            ]
        );
        assert_eq!(
            addresses(Some("https://localhost:8443/"), Some(LIST)),
            vec!["https://localhost:8443".to_string()]
        );
        assert!(addresses(None, Some("not json")).is_empty());
    }

    #[test]
    fn a_debug_build_ignores_the_list_but_takes_the_override() {
        assert!(addresses(None, None).is_empty());
        assert_eq!(
            addresses(Some("https://localhost:8443"), None),
            vec!["https://localhost:8443".to_string()]
        );
        if option_env!("PAPOTE_RELEASE_URL").is_none() {
            let built = catalogue(None, None).addresses;
            match cfg!(debug_assertions) {
                true => assert!(built.is_empty(), "a debug build reads no list"),
                false => assert_eq!(built, addresses(None, Some(REPOSITORIES_FILE))),
            }
        }
    }
}
