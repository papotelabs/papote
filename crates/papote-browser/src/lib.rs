//! The core browser service of the Browser plugin (wiki: Browser plugin › The engine).
//!
//! The engine, its process and its pixels belong to the core, never to the plugin (decision 11):
//! the plugin's backend reaches it through the `browser.*` core requests, which [`Browser`]
//! answers on top of [`BrowserService`]. This crate:
//!
//! - **finds the engine** ([`find`]): the `browser` setting when given, else the default browser
//!   of the machine that runs the server when it is Chromium-based, else an installed Edge or
//!   Chrome (decision 2). Only Chromium-based browsers: the engine is driven over CDP;
//! - **starts it headless** on Papote's one shared profile ([`profile_dir`], decision 4), never
//!   the person's everyday profile, with the debugging channel on a pipe ([`launch`],
//!   [`CdpPipe`]): no port, so no other program can reach it (threat model: anything that
//!   reaches the channel controls the signed-in profile);
//! - **falls back to a temporary profile** while another browser holds the shared one (a
//!   Chromium profile folder serves one browser process): a new folder under
//!   [`temp_profiles_dir`], with no site signed in, removed when that engine stops.
//!   [`EngineInfo::temporary_profile`] says so, and `browser.open` with it
//!   ([`TEMPORARY_PROFILE_NOTICE`]). The next start tries the shared profile again;
//! - **stops it when idle** ([`BrowserService`], after [`DEFAULT_IDLE`], server-wide and not a
//!   setting), and closes a conversation's page after its own idle time ([`PAGE_IDLE`],
//!   10 minutes without a call from that conversation or a stream watching the page);
//! - **guards an agent's page** ([`Browser`]): its own requests pass the origin rules, names
//!   resolved, and the machine's own services are reached only from a local page.
//!
//! Every process goes through `papote-process`: the browser's whole tree lives in a Job object
//! (Windows) or process group (Unix) and dies with the service.

// Makes the checkout a build input: see PAPOTE_CHECKOUT in .cargo/config.toml.
const _: Option<&str> = option_env!("PAPOTE_CHECKOUT");

mod active;
mod audit;
mod capture;
mod cdp;
mod check;
mod choose;
mod client;
mod dialog;
mod disclose;
mod disguise;
mod guard;
mod highlight;
mod input;
mod input_scripts;
mod keys;
mod launch;
mod layout;
mod load_error;
mod locate;
mod lookup;
mod marked;
mod navigation;
mod on_page;
mod ops;
mod page;
mod page_idle;
mod page_log;
mod page_log_site;
mod pages;
mod pages_call;
mod pages_tabs;
mod popups;
mod profile;
mod record;
mod record_encoder;
mod record_file;
mod relay;
mod release;
mod resolve;
mod screencast;
mod scripts;
mod service;
mod site_watch;
mod slot;
mod tabs;
mod top;
mod typing;
mod webm_duration;
mod webrtc;
mod wheel;
mod world;

#[cfg(test)]
mod choose_tests;
#[cfg(test)]
mod history_tests;
#[cfg(test)]
mod parse_tests;
#[cfg(test)]
mod profile_tests;
#[cfg(test)]
mod test_pipe;

pub use cdp::{CdpPipe, MAX_MESSAGE};
pub use choose::{Choice, DefaultBrowser, DefaultLookup, Facts, Reason, choose, is_chromium};
pub use launch::{Engine, EngineInfo, launch};
pub use lookup::{facts, find};
pub use pages::Browser;
pub use profile::{TEMPORARY_PROFILE_NOTICE, temp_profiles_dir};
pub use resolve::{Lookup, system_lookup};
pub use service::{
    BrowserService, DEFAULT_IDLE, DEFAULT_START_TIMEOUT, EngineConfig, PAGE_IDLE, profile_dir,
    screenshots_dir,
};

use std::path::PathBuf;

/// Why the engine could not be found, started or stopped. Each message is written for the
/// person: it says what was looked at and what to do.
#[derive(Debug, thiserror::Error)]
pub enum BrowserError {
    /// No Chromium-based browser: the default is another kind (or unknown) and neither Edge nor
    /// Chrome is installed. `seen` says what the default browser was.
    #[error(
        "no Chromium-based browser was found: {seen}, and neither Microsoft Edge nor Google \
         Chrome is installed. Install one of them, or set the Browser plugin's `browser` \
         setting to the program of a Chromium-based browser"
    )]
    NotFound {
        /// What was found as the machine's default browser, in words.
        seen: String,
    },
    /// The `browser` setting names a program that is not there.
    #[error("the Browser plugin's `browser` setting names {}, which does not exist", path.display())]
    SettingMissing {
        /// The path, as set.
        path: PathBuf,
    },
    /// The profile folder could not be created.
    #[error("could not create the browser profile folder {}: {source}", path.display())]
    Profile {
        /// The folder.
        path: PathBuf,
        /// The OS error.
        source: std::io::Error,
    },
    /// The browser could not be started, waited for or stopped.
    #[error(transparent)]
    Process(#[from] papote_process::ProcessError),
    /// The browser's debugging channel ended before it answered its first command: another
    /// browser holding the profile, a program that is not Chromium-based, a crash. On the
    /// shared profile, the two exit codes a browser leaves with when the profile is held are
    /// taken as the first of them and the start is retried on a temporary profile
    /// ([`BrowserService::start`]); this error is then seen only when that start failed too.
    #[error("{browser} exited before opening its debugging channel ({status}){output}")]
    ExitedEarly {
        /// The browser's name.
        browser: String,
        /// How it ended, in words.
        status: String,
        /// Its exit code; `None` when the exit was not seen or had no code (ended by a signal).
        /// What tells a held profile (0, 21) from a crash.
        code: Option<i32>,
        /// Its last lines of error output, prefixed with ": ", or empty.
        output: String,
    },
    /// The browser ran but its debugging channel never answered.
    #[error(
        "{browser} did not open its debugging channel within {seconds} s; is it a \
         Chromium-based browser?{output}"
    )]
    StartTimeout {
        /// The browser's name.
        browser: String,
        /// The time it was given.
        seconds: u64,
        /// Its last lines of error output, prefixed with ": ", or empty.
        output: String,
    },
    /// The debugging channel has ended: the browser exited or was stopped. The next
    /// [`BrowserService::start`] starts a new one.
    #[error("the browser's debugging channel is closed; the browser has stopped")]
    ChannelClosed,
    /// A message for the debugging channel held a NUL byte, which ends a message on the pipe.
    #[error("a message for the browser cannot hold a NUL byte")]
    BadMessage,
    /// Looking for the browser (the setting's program, the default, Edge, Chrome) could not
    /// run; no browser is started rather than one the setting did not name.
    #[error("could not look for the browser to start: {0}")]
    Lookup(String),
}
