//! Code the plugins' backends share: [`hardening`] (what keeps a repository from making git run
//! a program; the Git and the Security plugins), [`paths`] (host paths, compared and checked
//! against the workspace folder; the Git, the Security and the Files plugins), [`linediff`] (the
//! hunks between two texts, by lines; the Files and the Git plugins), [`redact`] (credentials
//! taken out of URLs; the Git and the Security plugins), [`stored_file`] (a JSON file read up to
//! a cap and replaced whole; the Calendar, the Dashboard and the Runner plugins), [`fence`] (a
//! forged marker defused in untrusted text; the Email and the Runner plugins), [`percent`] (a
//! route's segment decoded; the Mockups and the Wiki plugins) and [`core_request`] (the core's
//! requests behind a trait; the Runner and the Terminal plugins), and, for the tests of any
//! plugin, [`testing`] (feature `testing`).

// Makes the checkout a build input: see PAPOTE_CHECKOUT in the repository's .cargo/config.toml.
const _: Option<&str> = option_env!("PAPOTE_CHECKOUT");

pub mod core_request;
pub mod fence;
pub mod hardening;
pub mod linediff;
pub mod paths;
pub mod percent;
pub mod redact;
#[cfg(any(test, feature = "stored-file"))]
pub mod stored_file;
#[cfg(any(test, feature = "testing"))]
pub mod testing;
