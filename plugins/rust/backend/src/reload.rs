//! Loading a project whose build scripts are not trusted: rust-analyzer runs with
//! `cargo.autoreload` off, so it never reads the project's cargo and toolchain files again on its
//! own; the plugin checks them again ([`trust::vet`]) each time rust-analyzer asks for a reload,
//! and only then lets it load.
//! rust-analyzer asks even at its start: once it has scanned the files of the toolchain's
//! library, it counts them as a change of the workspace, and stays on its empty first load.
//! It asks in words only: `experimental/serverStatus` carries a health, a `quiescent` flag and a
//! message, and no field says a reload is wanted. So the message is matched against
//! [`ASKS_RELOAD`]. A status that is not ok and does not hold those words, quiescent on that
//! first load, gets the same checked reload all the same (a rust-analyzer that words it
//! otherwise, or that has nothing to scan), so no empty first load is taken as final. Once a
//! lent load ended, a warning is no failed load: rust-analyzer loaded the project and says what
//! it lacks (with a toolchain without `rust-src`, "has sysroot errors … try running `rustup
//! component add rust-src`": no standard library, the project's own code answers), which
//! `status` passes on; an `error` health fails the load ([`Readiness::Failed`]) in its words.
//!
//! `rust-analyzer/reloadWorkspace` is no way to load: rust-analyzer 1.88 queues the reload and
//! starts it only while `cargo.autoreload` is on (sent right after `initialized`, or once the
//! status asked for it, it is answered and nothing loads). So the plugin lends `cargo.autoreload`
//! on for one pull of the configuration ([`Session::lend_config`]): rust-analyzer starts the
//! queued reload as it applies it, and pulls the configuration with autoreload off right after
//! (within a millisecond, in its LSP traffic). All of it happens within the call that checked
//! the files: [`reload`] pumps rust-analyzer's messages, others included, until the kept
//! configuration was pulled back, waiting by the clock, never by a count of reads. A lend not
//! pulled in time is withdrawn, so no later pull gets it; one not pulled back within
//! [`RETURN_WITHIN`] stops rust-analyzer, since autoreload may still be on. So the call never
//! ends with autoreload lent, and nothing that does not read rust-analyzer (`rust.build`,
//! `rust.test`) can run meanwhile.
//!
//! What is left open: the time from the check to the end of that load. rust-analyzer runs
//! `cargo metadata` and other cargo and rustc programs while it loads, each reading the files
//! again (its `Fetching` step: a fraction of a second on a small project, more on a large one); a
//! file changed meanwhile is read unchecked by that load. So once the load ends (rust-analyzer
//! quiescent again), the files are checked again, and a refusal stops rust-analyzer: a key
//! added during the load runs at most in that load, never after. A change after it makes
//! rust-analyzer ask again, and is checked then.
//!
//! A check that refuses stops rust-analyzer with no reload, with the same refusal as at a start,
//! and the next call's start refuses again without starting it. A toolchain that changed stops it
//! too, rather than load with the old pin: the next call starts it with the new one. The lends
//! are bounded per load ([`MAX_RELOADS`]), so a status that keeps asking cannot loop.

use std::time::{Duration, Instant};

use papote_plugin_common::host::Host;
use papote_plugin_common::session::{Lend, RETURN_WITHIN, Readiness, Session};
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
/// How a status's health reads when rust-analyzer failed (the session words it `<health>: <message>`).
const ERROR: &str = "error";
/// The longest wait of one read while [`reload`] waits for a pull.
const READ_MS: u32 = 100;

/// [`Server::tend`](papote_plugin_common::server::Server::tend) for rust-analyzer: nothing for a
/// trusted project (rust-analyzer reloads on its own, the project is `Ready` from the start).
pub fn tend(session: &mut Session<RustAnalyzer>, host: &dyn Host) -> Result<(), String> {
    let Some(pinned) = Pins::of_session(session.pinned()) else { return Ok(()) };
    // [`reload`] never leaves a lend served and not returned; should one be, it is stopped here.
    if let Some(Lend::Unreturned(waited)) = session.lend() {
        return if waited < RETURN_WITHIN { Ok(()) } else { Err(not_returned()) };
    }
    if session.lend_unanswered().is_some_and(|waited| waited < NO_ANSWER) || !session.quiescent() {
        return Ok(());
    }
    let load_ended = session.lend() == Some(Lend::Returned);
    if load_ended {
        // The lent load ended: what it read meanwhile is checked again.
        session.end_lend();
        check(host, &pinned)?;
        eprintln!("rust-analyzer: its reload ended; the project's files passed the check again");
    }
    match session.health().map(str::to_owned) {
        None => {
            ready(session);
            Ok(())
        }
        Some(health) if health.contains(ASKS_RELOAD) => reload(session, host, &pinned),
        // Loaded, with a warning `status` passes on (a toolchain without `rust-src`: no standard
        // library, the project's own code still answered); or not, in its words.
        Some(health) if load_ended => {
            if health.starts_with(ERROR) {
                session.set_readiness(Readiness::Failed(load_failed(&health)));
            } else {
                ready(session);
            }
            Ok(())
        }
        // Not asked in the words known, on its first load: the same checked reload all the same.
        Some(_) if session.readiness().is_loading() => reload(session, host, &pinned),
        // Loaded, or failed: its word is `status`'s to pass on.
        Some(_) => Ok(()),
    }
}

fn ready(session: &mut Session<RustAnalyzer>) {
    if *session.readiness() != Readiness::Ready {
        session.set_readiness(Readiness::Ready);
    }
}

/// The reload rust-analyzer asked for (or its first load wants, not ok), after a check of the
/// project's files; done, autoreload off again, before it returns.
fn reload(session: &mut Session<RustAnalyzer>, host: &dyn Host, pinned: &Pins) -> Result<(), String> {
    if session.lends() >= MAX_RELOADS {
        if !matches!(session.readiness(), Readiness::Failed(_)) {
            session.set_readiness(Readiness::Failed(still_asking()));
        }
        return Ok(());
    }
    check(host, pinned)?;
    session.set_readiness(Readiness::Loading(LOADING.to_owned()));
    let lent = Instant::now();
    session.lend_config(json!({ "cargo": { "autoreload": true } })).map_err(|failure| failure.message::<RustAnalyzer>())?;
    // Its pull answered now, not at the next tick: the shorter the time from the check to
    // cargo's read, the better. The lend waits a bounded time (the session withdraws it).
    while session.lend() == Some(Lend::Waiting) && session.ended().is_none() {
        session.pump(READ_MS);
    }
    if session.lend().is_none_or(|lend| lend == Lend::Waiting) || session.ended().is_some() {
        // Not pulled: withdrawn, so a pull made later for another reason gets autoreload off.
        session.end_lend();
        eprintln!("rust-analyzer: a reload was lent after a check, not pulled, and withdrawn");
        return Ok(());
    }
    // Pulled: autoreload stays on until rust-analyzer pulls the kept configuration back.
    while let Some(Lend::Unreturned(waited)) = session.lend() {
        if session.ended().is_some() {
            // It stopped: nothing of it runs any more, and its next start checks again.
            return Ok(());
        }
        if waited >= RETURN_WITHIN {
            return Err(not_returned());
        }
        session.pump(READ_MS);
    }
    eprintln!("rust-analyzer: a reload let through after a check; autoreload off again {} ms after it was lent", lent.elapsed().as_millis());
    Ok(())
}

/// The project's files checked again, against the pins rust-analyzer was started with.
fn check(host: &dyn Host, pinned: &Pins) -> Result<(), String> {
    let pins = trust::vet(host)?;
    if pins.toolchain != pinned.toolchain {
        return Err(toolchain_changed(pinned.toolchain.as_deref(), pins.toolchain.as_deref()));
    }
    Ok(())
}

fn not_returned() -> String {
    format!(
        "rust-analyzer was stopped: it was let reload the project once with its automatic reloads on, and did not take \
         them back off within {} s, so it could have loaded a later change of the project's cargo files unchecked. The \
         next call starts it again.",
        RETURN_WITHIN.as_secs()
    )
}

fn load_failed(health: &str) -> String {
    format!(
        "rust-analyzer could not load the project, and says \"{health}\". Fix what it names (call rust.status for what \
         it says now); the next reload it asks for is checked and let through."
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
