//! Random numbers and new ids. In the component the numbers come from `wasi:random`, the
//! runner's cryptographically secure generator; natively (tests) from std's `RandomState`,
//! unpredictable but not cryptographic.

use std::time::{SystemTime, UNIX_EPOCH};

const CROCKFORD: &[u8; 32] = b"0123456789ABCDEFGHJKMNPQRSTVWXYZ";

/// A random 64-bit number, from `wasi:random`.
#[cfg(target_arch = "wasm32")]
pub fn random_u64() -> u64 {
    wasip2::random::random::get_random_u64()
}

/// A random 64-bit number: each `RandomState` has its own keys, so each call differs.
#[cfg(not(target_arch = "wasm32"))]
pub fn random_u64() -> u64 {
    use std::collections::hash_map::RandomState;
    use std::hash::{BuildHasher, Hasher};
    let mut h = RandomState::new().build_hasher();
    h.write_u64(0x9e37_79b9_7f4a_7c15);
    h.finish()
}

fn random_u128() -> u128 {
    (u128::from(random_u64()) << 64) | u128::from(random_u64())
}

/// A ULID's 26 characters for `millis` and `random` (its low 80 bits).
pub fn ulid_of(millis: u64, random: u128) -> String {
    let value: u128 =
        ((u128::from(millis) & 0xFFFF_FFFF_FFFF) << 80) | (random & ((1u128 << 80) - 1));
    (0..26)
        .rev()
        .map(|i| char::from(CROCKFORD[((value >> (i * 5)) & 31) as usize]))
        .collect()
}

/// A new Papote id, `<prefix>_<ULID>` (`d_01J…`): sorted by creation time, unique.
pub fn new_id(prefix: &str) -> String {
    let millis = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as u64);
    format!("{prefix}_{}", ulid_of(millis, random_u128()))
}

/// `bits` as a UUID v4: the version and variant bits set, in the 8-4-4-4-12 hex form.
pub fn uuid_of(bits: u128) -> String {
    let bits = (bits & !(0xf << 76) & !(0x3 << 62)) | (0x4 << 76) | (0x2 << 62);
    let hex = format!("{bits:032x}");
    format!(
        "{}-{}-{}-{}-{}",
        &hex[..8],
        &hex[8..12],
        &hex[12..16],
        &hex[16..20],
        &hex[20..]
    )
}

/// A fresh UUID v4, for a format that wants one (the wiki's).
pub fn new_uuid() -> String {
    uuid_of(random_u128())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ids_are_prefixed_ulids_and_differ() {
        let (a, b) = (new_id("p"), new_id("p"));
        assert_ne!(a, b);
        assert!(a.starts_with("p_") && a.len() == 28, "{a}");
        assert!(a[2..].bytes().all(|c| CROCKFORD.contains(&c)), "{a}");
        assert_eq!(ulid_of(0, 0), "00000000000000000000000000");
        assert_eq!(ulid_of(1, 0), "00000000010000000000000000");
        assert_eq!(ulid_of(0, u128::MAX), "0000000000ZZZZZZZZZZZZZZZZ");
    }

    #[test]
    fn uuids_are_v4_and_differ() {
        let (a, b) = (new_uuid(), new_uuid());
        assert_ne!(a, b);
        assert_eq!((a.len(), &a[14..15]), (36, "4"), "{a}");
        assert!(matches!(&a[19..20], "8" | "9" | "a" | "b"), "{a}");
        assert_eq!(uuid_of(0), "00000000-0000-4000-8000-000000000000");
        assert_eq!(uuid_of(u128::MAX), "ffffffff-ffff-4fff-bfff-ffffffffffff");
    }

    #[test]
    fn random_numbers_differ() {
        assert_ne!(random_u64(), random_u64());
    }
}
