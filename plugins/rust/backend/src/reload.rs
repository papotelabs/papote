//! Loading a project whose build scripts are not trusted: rust-analyzer runs with
//! `cargo.autoreload` off, so it never reads the project's cargo and toolchain files again on its
//! own; the plugin checks them again ([`trust::vet`]) each time rust-analyzer asks for a reload,
//! and only then lets it load.
//!
//! rust-analyzer asks even at its start: once it has scanned the files of the toolchain's
//! library, it counts them as a change of the workspace, and stays on its empty first load.
//! It asks in words only: `experimental/serverStatus` carries a health, a `quiescent` flag and a
//! message, and no field says a reload is wanted. So the message is matched against
//! [`ASKS_RELOAD`]; one that is not ok and does not hold those words, while the project loads,
//! fails it ([`Readiness::Failed`]) with rust-analyzer's own words, so a rust-analyzer that words
//! it otherwise shows up as a refusal, never as empty answers.
//!
//! `rust-analyzer/reloadWorkspace` is no way to load: rust-analyzer 1.88 queues the reload and
//! starts it only while `cargo.autoreload` is on (sent right after `initialized`, or once the
//! status asked for it, it is answered and nothing loads). So the plugin lends `cargo.autoreload`
//! on for one pull of the configuration ([`Session::lend_config`]): rust-analyzer starts the
//! queued reload as it applies it, and pulls the configuration with autoreload off right after.
//!
//! What is left open: the time from the check to cargo's and rustup's own read of the files.
//! The plugin answers the pull within the same call as the check (no tick of the timer between),
//! and rust-analyzer starts `cargo metadata` as it applies that answer, so the gap is a few
//! milliseconds plus cargo's start; a file changed in that gap is read unchecked, once, by that
//! load. A change after it makes rust-analyzer ask again, and is checked then.
//!
//! A check that refuses stops rust-analyzer with no reload, with the same refusal as at a start,
//! and the next call's start refuses again without starting it. A toolchain that changed stops it
//! too, rather than load with the old pin: the next call starts it with the new one. The lends
//! are bounded per load ([`MAX_RELOADS`]), so a status that keeps asking cannot loop.

use std::time::Duration;

use papote_plugin_common::host::Host;
use papote_plugin_common::session::{Readiness, Session};
use serde_json::json;

use crate::server::RustAnalyzer;
use crate::trust::{self, Pins};

/// The words of rust-analyzer's status asking for a reload ("Auto-reloading is disabled and the
/// workspace has changed, a manual workspace reload is required.", in rust-analyzer 1.88).
pub const ASKS_RELOAD: &str = "a manual workspace reload is required";
/// What rust-analyzer is doing while the project is not loaded, to finish "rust-analyzer is …".
pub const LOADING: &str = "loading the project";
/// The reloads lent per load, at most: past them, the project fails to load.
pub const MAX_RELOADS: u32 = 3;
/// How long the plugin waits for rust-analyzer's first status after a lend before it reads the
/// status it had before as its answer.
pub const NO_ANSWER: Duration = Duration::from_secs(10);
/// The reads, of 100 ms at most, that wait for rust-analyzer's pull after a lend.
const PULL_READS: usize = 10;

/// [`Server::tend`](papote_plugin_common::server::Server::tend) for rust-analyzer: nothing for a
/// trusted project (rust-analyzer reloads on its own, the project is `Ready` from the start).
pub fn tend(session: &mut Session<RustAnalyzer>, host: &dyn Host) -> Result<(), String> {
    let Some(pinned) = Pins::of_session(session.pinned()) else { return Ok(()) };
    if session.lend_unanswered().is_some_and(|waited| waited < NO_ANSWER) || !session.quiescent() {
        return Ok(());
    }
    match session.health().map(str::to_owned) {
        None => {
            if *session.readiness() != Readiness::Ready {
                session.set_readiness(Readiness::Ready);
            }
            Ok(())
        }
        Some(health) if health.contains(ASKS_RELOAD) => reload(session, host, &pinned),
        Some(health) => {
            if session.readiness().is_loading() {
                session.set_readiness(Readiness::Failed(unknown_status(&health)));
            }
            Ok(())
        }
    }
}

/// The reload rust-analyzer asked for, after a check of the project's files.
fn reload(session: &mut Session<RustAnalyzer>, host: &dyn Host, pinned: &Pins) -> Result<(), String> {
    if session.lends() >= MAX_RELOADS {
        if !matches!(session.readiness(), Readiness::Failed(_)) {
            session.set_readiness(Readiness::Failed(still_asking()));
        }
        return Ok(());
    }
    let pins = trust::vet(host)?;
    if pins.toolchain != pinned.toolchain {
        return Err(toolchain_changed(pinned.toolchain.as_deref(), pins.toolchain.as_deref()));
    }
    session.set_readiness(Readiness::Loading(LOADING.to_owned()));
    session.lend_config(json!({ "cargo": { "autoreload": true } })).map_err(|failure| failure.message::<RustAnalyzer>())?;
    // Its pull answered now, not at the next tick: the shorter the time from the check to
    // cargo's read, the better.
    for _ in 0..PULL_READS {
        if !session.lend_waiting() || session.ended().is_some() {
            break;
        }
        session.pump(100);
    }
    Ok(())
}

fn unknown_status(health: &str) -> String {
    format!(
        "rust-analyzer has not loaded the project, and says \"{health}\". The Rust plugin loads a project whose build \
         scripts are not trusted only when rust-analyzer asks for a reload in the words \"{ASKS_RELOAD}\"; a \
         rust-analyzer that words it otherwise is not understood. Call rust.status for what it says now; if you trust \
         this project, turn on \"Run this project's build scripts and proc macros\" in the Rust plugin's settings."
    )
}

fn still_asking() -> String {
    format!(
        "rust-analyzer still asks for a reload of the project after {MAX_RELOADS} reloads, so the Rust plugin \
         stopped reloading it: its answers would be empty. It tries again when rust-analyzer next starts (after it \
         stopped, idle). If you trust this project, turn on \"Run this project's build scripts and proc macros\" in \
         the Rust plugin's settings."
    )
}

fn toolchain_changed(before: Option<&str>, now: Option<&str>) -> String {
    let name = |toolchain: Option<&str>| toolchain.map_or_else(|| "the default toolchain".to_owned(), |name| format!("`{name}`"));
    format!(
        "rust-analyzer was stopped: this project's toolchain changed from {} to {} since it started, and it would load \
         the project with the old one. The next call starts it again with {}.",
        name(before),
        name(now),
        name(now)
    )
}
