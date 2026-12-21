//! The OS-backed ports: the clock and the id source.

use papote_core::ids::IdGen;
use papote_core::time::{Clock, Timestamp};
use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};

/// The system clock.
#[derive(Debug, Default)]
pub struct SystemClock;

impl Clock for SystemClock {
    fn now(&self) -> Timestamp {
        let ms = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |d| i64::try_from(d.as_millis()).unwrap_or(i64::MAX));
        Timestamp(ms)
    }
}

/// ULIDs, monotonic within a millisecond so ids made in a row keep their order.
#[derive(Default)]
pub struct UlidIds(Mutex<ulid::Generator>);

impl IdGen for UlidIds {
    fn ulid(&self) -> String {
        let mut generator = self.0.lock().unwrap_or_else(|p| p.into_inner());
        // On overflow (2^80 ids in one millisecond) a fresh random ULID is still unique.
        generator
            .generate()
            .unwrap_or_else(|_| ulid::Ulid::new())
            .to_string()
    }

    fn secret_bytes(&self) -> Option<[u8; 16]> {
        let mut bytes = [0_u8; 16];
        getrandom::fill(&mut bytes).ok()?;
        Some(bytes)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use papote_core::ids::MessageId;

    #[test]
    fn ids_are_valid_and_ordered() {
        let ids = UlidIds::default();
        let a = MessageId::generate(&ids);
        let b = MessageId::generate(&ids);
        assert!(MessageId::parse(a.as_str()).is_ok());
        assert!(a < b);
        assert!(SystemClock.now().0 > 1_700_000_000_000);
    }

    #[test]
    fn go_ahead_tokens_are_128_random_bits() {
        let ids = UlidIds::default();
        let token = papote_core::plugin::plugin_start::new_token(&ids).unwrap();
        let again = papote_core::plugin::plugin_start::new_token(&ids).unwrap();
        let hex = token.strip_prefix("st_").unwrap();
        assert_eq!(hex.len(), 32);
        assert!(hex.bytes().all(|b| b.is_ascii_hexdigit()));
        assert_ne!(token, again);
    }
}
