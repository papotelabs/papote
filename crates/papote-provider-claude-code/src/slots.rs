//! The process slots (`claudeMaxProcesses`): at most `max` conversations with a `claude`
//! process at once, or any number without a limit; the slots the CLI providers share
//! ([`papote_provider_cli_common::slots`]). A nested `call_agent` shares its caller's slot.

pub(crate) use papote_provider_cli_common::slots::{Slot, Slots};
