//! Whether the project is loaded, as the plugin judges from what the server said. A server can be
//! quiescent with no project loaded (rust-analyzer waiting for a reload it will not start on its
//! own), and then answers every question about a place with nothing: the tools wait while the
//! project is [`Readiness::Loading`], answer busy past their time, and refuse while it
//! [`Readiness::Failed`], rather than give an empty answer as final.

use super::Session;
use crate::server::Server;

/// The project as the plugin sees it loaded. A server whose plugin says nothing is `Ready`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub enum Readiness {
    /// Loaded, or the plugin does not tell.
    #[default]
    Ready,
    /// Not loaded yet: what it is doing, to finish "X is …" (`loading the project`).
    Loading(String),
    /// It will not load: why, for the agent, whole.
    Failed(String),
}

impl Readiness {
    /// Whether it is [`Readiness::Loading`].
    pub fn is_loading(&self) -> bool {
        matches!(self, Readiness::Loading(_))
    }
}

impl<S: Server> Session<S> {
    /// The project as the plugin last said it is.
    pub fn readiness(&self) -> &Readiness {
        &self.readiness
    }

    /// What the plugin now says of the project. `Ready` also starts [`Session::lends`] again
    /// from 0: a bound on them is a bound per load.
    pub fn set_readiness(&mut self, readiness: Readiness) {
        if readiness == Readiness::Ready {
            self.lends = 0;
        }
        self.readiness = readiness;
    }

    /// Whether its last `experimental/serverStatus` said it is quiescent (always, for a server
    /// that sends none).
    pub fn quiescent(&self) -> bool {
        self.quiescent
    }
}
