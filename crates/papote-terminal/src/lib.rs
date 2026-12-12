//! The core of the Terminal plugin (wiki: Terminal plugin): the shells found on the machine,
//! the VT emulator and the sessions. The PTY itself is `papote-process::pty`; this crate
//! never spawns a process except through `papote-process`.

pub mod emulator;
pub mod profiles;
pub mod session;
