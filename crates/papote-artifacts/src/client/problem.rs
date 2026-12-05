//! What went wrong reading a source, in the three classes the person sees (wiki: Updates and
//! distribution › Fetching, states and what the person sees): `unreachable`, `expired`,
//! `untrusted`. The classes are the spec; mapping `tough`'s errors to them is here.
//!
//! **Fails closed:** an error this mapping does not know is `untrusted`, never `unreachable`,
//! so a new kind of verification failure is never worded as a network hiccup.

use jiff::Timestamp;
use tough::error::Error as TufError;

/// Why a source could not be read. Nothing new is listed from it until a check succeeds.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum SourceError {
    /// It could not be reached: DNS, connection, TLS, timeout, an HTTP error, a missing folder
    /// or file. Also a failure of this machine's own state folder, said as such.
    #[error("{0}")]
    Unreachable(String),
    /// Its signed metadata expired: the publisher has not renewed the signatures.
    #[error("{message}")]
    Expired {
        /// For the log and the row.
        message: String,
        /// When the first role lapsed, when it could be read.
        on: Option<Timestamp>,
    },
    /// A signature or the root did not verify, a version went backwards, the metadata is
    /// malformed or oversized, or the trusted root is missing or not the one confirmed.
    #[error("{0}")]
    Untrusted(String),
}

impl SourceError {
    /// The class of a `tough` load error, with its message.
    pub fn from_tuf(e: &TufError) -> SourceError {
        let message = e.to_string();
        if not_as_signed(e) {
            return SourceError::Untrusted(message);
        }
        match e {
            TufError::Transport { .. } => SourceError::Unreachable(message),
            TufError::ExpiredMetadata { .. } => SourceError::Expired { message, on: None },
            // This machine's own state folder or clock, not the source: said as unreachable
            // (it could not be read now), with the cause in the message.
            TufError::DatastoreInit { .. }
            | TufError::DatastoreCreate { .. }
            | TufError::DatastoreOpen { .. }
            | TufError::DatastoreRemove { .. }
            | TufError::DatastoreSerialize { .. }
            | TufError::DirCreate { .. }
            | TufError::FileWrite { .. }
            | TufError::NamedTempFileCreate { .. }
            | TufError::NamedTempFilePersist { .. }
            | TufError::JoinSpawnBlockingTask { .. } => {
                SourceError::Unreachable(format!("this computer's copy of it: {message}"))
            }
            // Everything else is the repository's content: refused.
            _ => SourceError::Untrusted(message),
        }
    }
}

/// Whether `e` is a file that is not the one signed: a SHA-256 or a length that differs from
/// what the role above it signed. `tough` checks both as the bytes arrive and wraps the failure
/// as a transport error, so its causes are read: such a file is `untrusted`, never
/// `unreachable`, whether it is metadata (a snapshot changed after signing) or a package.
pub(crate) fn not_as_signed(e: &TufError) -> bool {
    let mut cause: Option<&(dyn std::error::Error + 'static)> = Some(e);
    while let Some(c) = cause {
        if let Some(TufError::HashMismatch { .. } | TufError::MaxSizeExceeded { .. }) =
            c.downcast_ref::<TufError>()
        {
            return true;
        }
        cause = c.source();
    }
    false
}
