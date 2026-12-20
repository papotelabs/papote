//! The core of the Terminal plugin (wiki: Terminal plugin): the shells found on the machine,
//! the VT emulator and the sessions. The PTY itself is `papote-process::pty`; this crate
//! never spawns a process except through `papote-process`.

// Makes the checkout a build input: see PAPOTE_CHECKOUT in .cargo/config.toml.
const _: Option<&str> = option_env!("PAPOTE_CHECKOUT");

pub mod emulator;
pub mod profiles;
pub mod session;
