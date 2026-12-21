//! Code the plugins' backends share: [`hardening`] (what keeps a repository from making git run
//! a program; the Git and the Security plugins) and [`paths`] (host paths, compared and checked
//! against the workspace folder; the Git, the Security and the Files plugins).

pub mod hardening;
pub mod paths;
