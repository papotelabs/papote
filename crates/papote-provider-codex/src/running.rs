//! The segments running now, by conversation, so a purged conversation's `codex` cannot
//! outlive it ([`crate::CodexProvider`]'s `forget_conversation`): the registry the CLI
//! providers share ([`papote_provider_cli_common::running`]).

pub(crate) use papote_provider_cli_common::running::{Running, Tree};
