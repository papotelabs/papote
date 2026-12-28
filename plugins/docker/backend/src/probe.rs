//! The engine's last answer when it could not list the containers, kept for a short while.
//!
//! The tab asks at every open and at each sub-tab (Containers, Connections), and an engine that
//! does not answer takes up to the call's whole budget to say so; a program the plugin may not run
//! is refused again each time, and the core tells the person of each refusal. So `missing` and
//! `unavailable` are kept for [`KEEP_MS`], for the program they were said of, and shared by both
//! sub-tabs. A list that worked is never kept. Asked again at once: on Read again (`fresh`), after
//! an engine start or stop ([`Probe::forget`]), and when the `command` setting names another program.

use crate::containers::{self, ContainerList, Containers, Listing};
use crate::host::Host;

/// How long an engine that could not list the containers is not asked again.
pub const KEEP_MS: u64 = 30_000;

struct Kept {
    at_ms: u64,
    program: String,
    answer: Containers,
}

#[derive(Default)]
pub struct Probe {
    kept: Option<Kept>,
}

impl Probe {
    /// Forgets the kept answer: the next list asks the engine.
    pub fn forget(&mut self) {
        self.kept = None;
    }

    /// [`containers::list`], or the kept answer while it holds; `fresh` asks the engine whatever is kept.
    pub fn list(&mut self, host: &mut dyn Host, program: &str, images: &[String], listing: Listing, fresh: bool) -> ContainerList {
        let now = host.now_ms();
        let held = self.kept.as_ref().filter(|kept| !fresh && kept.program == program && now.saturating_sub(kept.at_ms) < KEEP_MS);
        if let Some(kept) = held {
            return ContainerList { containers: kept.answer.clone(), workspace: None };
        }
        let listed = containers::list(host, program, images, listing);
        self.kept = match &listed.containers {
            Containers::Available { .. } => None,
            // Kept from when it was said: the run itself may have taken seconds.
            down => Some(Kept { at_ms: host.now_ms(), program: program.to_owned(), answer: down.clone() }),
        };
        listed
    }
}
