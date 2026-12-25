//! Saving the remote backend: the saved key never goes to another origin, and key and address
//! change together.

use super::*;
use crate::remote_address::{AccessKey, parse_address};
use crate::remote_keys::MemoryKeys;
use crate::remote_testing::folder;
use std::sync::atomic::{AtomicBool, Ordering};

const KEY: &str = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";
const OTHER: &str = "fedcba9876543210fedcba9876543210fedcba9876543210fedcba9876543210";

/// The address file's address and the keychain's entry.
fn saved_pair(r: &Remote) -> (Option<String>, Option<Stored>) {
    (
        r.saved_address().unwrap().map(|a| a.https()),
        r.keys.get().unwrap(),
    )
}

/// The key of an entry; a test asserts on it as a boolean, never formats it.
fn stored(origin: &str, key: &str) -> Option<Stored> {
    Some(Stored {
        origin: origin.into(),
        key: AccessKey::parse(key).unwrap(),
    })
}

#[test]
fn the_saved_key_never_goes_to_another_origin() {
    let d = folder("origin");
    let r = Remote::new(&d, Arc::new(MemoryKeys::default()), Env::default());
    let key = AccessKey::parse(KEY).unwrap();
    r.save(&parse_address("https://example.com").unwrap(), Some(&key))
        .unwrap();
    let before = saved_pair(&r);
    // A typo, another host, another port, an IP, a sub-domain: all another origin.
    for other in [
        "https://exampel.com",
        "https://example.com:8443",
        "https://example.com:443",
        "https://www.example.com",
        "https://example.com.evil.example",
        "https://127.0.0.1",
    ] {
        let why = r
            .save(&parse_address(other).unwrap(), None)
            .expect_err(other);
        assert!(why.contains("access key again"), "{other}: {why}");
        assert_eq!(saved_pair(&r), before, "{other} changed the setting");
    }
    // Case in the host, a scheme in capitals and a closing slash are the same origin.
    for same in [
        "https://EXAMPLE.com",
        "HTTPS://Example.Com/",
        "https://example.com/",
    ] {
        r.save(&parse_address(same).unwrap(), None).expect(same);
        assert_eq!(saved_pair(&r), before);
    }
    // With a new key, a new address is saved together with it.
    let new_key = AccessKey::parse(OTHER).unwrap();
    r.save(
        &parse_address("https://other.example").unwrap(),
        Some(&new_key),
    )
    .unwrap();
    assert!(
        saved_pair(&r)
            == (
                Some("https://other.example".into()),
                stored("https://other.example", OTHER)
            )
    );

    // Clearing removes the key too; a new address then needs a key.
    r.clear().unwrap();
    assert_eq!(saved_pair(&r), (None, None));
    assert!(
        r.save(&parse_address("https://example.com").unwrap(), None)
            .is_err()
    );
    let _ = std::fs::remove_dir_all(&d);
}

/// A keychain that can be made to refuse a new key.
struct Locked(MemoryKeys, AtomicBool);

impl KeyStore for Locked {
    fn get(&self) -> Result<Option<Stored>, String> {
        self.0.get()
    }
    fn set(&self, entry: &Stored) -> Result<(), String> {
        if self.1.load(Ordering::SeqCst) {
            return Err("The OS keychain refused: locked.".into());
        }
        self.0.set(entry)
    }
    fn delete(&self) -> Result<(), String> {
        self.0.delete()
    }
}

#[test]
fn a_new_key_is_never_paired_with_the_old_address() {
    let d = folder("together");
    let keys = Arc::new(Locked(MemoryKeys::default(), false.into()));
    let r = Remote::new(&d, keys.clone(), Env::default());
    r.save(
        &parse_address("https://example.com").unwrap(),
        Some(&AccessKey::parse(KEY).unwrap()),
    )
    .unwrap();
    let before = saved_pair(&r);
    let new = parse_address("https://other.example").unwrap();
    let new_key = AccessKey::parse(OTHER).unwrap();

    // The keychain refuses the new key: the address stays the old one.
    keys.1.store(true, Ordering::SeqCst);
    assert!(r.save(&new, Some(&new_key)).is_err());
    assert_eq!(saved_pair(&r), before, "a refused key moved the address");
    assert!(
        !d.join("remote.json.tmp").exists(),
        "a temporary file stayed"
    );
    keys.1.store(false, Ordering::SeqCst);

    // The file cannot be replaced (a folder sits in its place): the previous key comes back.
    std::fs::remove_file(d.join("remote.json")).unwrap();
    std::fs::create_dir(d.join("remote.json")).unwrap();
    assert!(r.save(&new, Some(&new_key)).is_err());
    assert_eq!(keys.get().unwrap(), before.1, "the new key stayed alone");
    assert!(
        !d.join("remote.json.tmp").exists(),
        "a temporary file stayed"
    );
    let _ = std::fs::remove_dir_all(&d);
}
