//! What the front door ([`crate::front`]) lets a connection hold before its handshake has
//! passed, and what bounds the long static answers, which are written without a seat.

use crate::connection::{
    HEAD_DEADLINE, MAX_UNAUTHENTICATED, MAX_UNAUTHENTICATED_PER_IP, PRE_AUTH_DEADLINE, TLS_DEADLINE,
};
use std::time::Duration;

/// How long the body of a sign-in has to arrive whole, from the end of its head. It is 4 KiB at
/// most and a browser sends it with the head: one that dawdles gives its seat back in seconds.
pub const BODY_DEADLINE: Duration = Duration::from_secs(3);

/// How long the peer of a long static answer may take no byte before it is given up on.
pub const WRITE_STALL: Duration = Duration::from_secs(20);

/// How many long static answers may be on their way at once. They hold no seat, so this is
/// what bounds their sockets, open files and buffers.
pub const MAX_DOWNLOADS: usize = 128;

/// How many of them one client address may have in a remote backend. A page load asks for its
/// chunks at once: over six connections from a browser straight to the server, and one per
/// chunk through an HTTP/2 proxy (about ten of the shell's files are over [`BIG_ANSWER`]). A
/// few tabs loading together fit, and one address still cannot take the whole pool.
pub const MAX_DOWNLOADS_PER_IP: usize = 32;

/// An answer whose body is longer than this is a long one: it gives its seat back before it is
/// written, takes one of the [`Limits::downloads`] instead, and its write has limits of its own
/// ([`Limits::stall`], [`write_limit`]).
pub const BIG_ANSWER: u64 = 32 * 1024;

/// How long the write of a static answer of `len` bytes may take in all: 30 s and 1 s more per
/// 16 KiB, at most 5 minutes. A link slower than that is given up on, even one that keeps
/// taking bytes.
pub fn write_limit(len: u64) -> Duration {
    Duration::from_secs((30 + len / (16 * 1024)).min(5 * 60))
}

/// What a connection may hold before its handshake has passed, and a long answer after it.
#[derive(Debug, Clone)]
pub struct Limits {
    /// How long it has in all: TLS, the head, a body, the answer's write.
    pub deadline: Duration,
    /// How long the TLS handshake has, from the accept.
    pub tls_deadline: Duration,
    /// How long the request head has to arrive whole, from the accept (the end of the TLS
    /// handshake on a TLS port).
    pub head_deadline: Duration,
    /// How long the body of a sign-in has to arrive whole, from the end of its head.
    pub body_deadline: Duration,
    /// How many such connections there may be at once.
    pub seats: usize,
    /// How many such connections one client address may hold at once.
    pub per_ip_seats: usize,
    /// How many long static answers may be on their way at once; one more is answered 503.
    pub downloads: usize,
    /// How many of them one client address may have at once; one more is answered 503.
    pub per_ip_downloads: usize,
    /// How long the peer of a long static answer may take no byte before it is given up on.
    pub stall: Duration,
}

impl Limits {
    /// A remote backend: the clients are the network's.
    pub fn remote() -> Self {
        Self {
            per_ip_seats: MAX_UNAUTHENTICATED_PER_IP,
            per_ip_downloads: MAX_DOWNLOADS_PER_IP,
            ..Self::local()
        }
    }

    /// The local sidecar: its only peer is the person's own machine, so one address may hold
    /// them all (the overall caps still hold).
    pub fn local() -> Self {
        Self {
            deadline: PRE_AUTH_DEADLINE,
            tls_deadline: TLS_DEADLINE,
            head_deadline: HEAD_DEADLINE,
            body_deadline: BODY_DEADLINE,
            seats: MAX_UNAUTHENTICATED,
            per_ip_seats: usize::MAX,
            downloads: MAX_DOWNLOADS,
            per_ip_downloads: usize::MAX,
            stall: WRITE_STALL,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_write_of_a_static_answer_grows_with_its_size_to_a_cap() {
        let secs = |len: u64| write_limit(len).as_secs();
        assert_eq!(secs(0), 30);
        assert_eq!(secs(16 * 1024 - 1), 30);
        assert_eq!(secs(16 * 1024), 31);
        // A 2 MB shell bundle on a 1 Mbit/s link takes about 16 s: well inside.
        assert!(secs(2 * 1024 * 1024) >= 30 + 128);
        assert!(write_limit(2 * 1024 * 1024) > PRE_AUTH_DEADLINE);
        // The longest file served (64 MiB) is capped at five minutes, and so is anything above.
        assert_eq!(secs(64 * 1024 * 1024), 300);
        assert_eq!(secs(u64::MAX), 300);
    }

    #[test]
    fn the_head_the_body_and_the_handshake_have_shorter_limits_than_the_whole() {
        for limits in [Limits::remote(), Limits::local()] {
            assert!(limits.head_deadline < limits.tls_deadline);
            assert!(limits.tls_deadline < limits.deadline);
            assert!(limits.body_deadline < limits.deadline);
            assert_eq!(limits.seats, 256);
            // A peer that takes nothing is dropped long before the shortest whole limit.
            assert!(limits.stall < write_limit(0));
        }
        assert_eq!(Limits::remote().per_ip_seats, 8);
    }

    #[test]
    fn a_page_load_fits_the_downloads_of_one_address_which_never_takes_them_all() {
        let limits = Limits::remote();
        // A browser straight to the server opens six connections; through an HTTP/2 proxy a
        // page asks for every chunk at once (about ten over `BIG_ANSWER`), and so may three tabs.
        assert!(limits.per_ip_downloads >= 3 * 10);
        // Three other addresses at their cap leave room for a fourth.
        assert!(limits.downloads >= 4 * limits.per_ip_downloads);
        assert_eq!(Limits::local().per_ip_downloads, usize::MAX);
    }
}
