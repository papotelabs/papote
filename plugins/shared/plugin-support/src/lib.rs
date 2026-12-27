//! Code the plugins' backends share: [`hardening`] (what keeps a repository from making git run
//! a program; the Git and the Security plugins), [`paths`] (host paths, compared and checked
//! against the workspace folder; the Git, the Security and the Files plugins), [`linediff`] (the
//! hunks between two texts, by lines; the Files and the Git plugins) and [`redact`] (credentials
//! taken out of URLs; the Git and the Security plugins), and, for the tests of any plugin,
//! [`testing`] (feature `testing`).

// Makes the checkout a build input: see PAPOTE_CHECKOUT in the repository's .cargo/config.toml.
const _: Option<&str> = option_env!("PAPOTE_CHECKOUT");

pub mod hardening;
pub mod linediff;
pub mod paths;
pub mod redact;
#[cfg(any(test, feature = "testing"))]
pub mod testing;
