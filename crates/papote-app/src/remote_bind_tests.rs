//! The access key is bound to its address: a rewritten address file, a save that stopped half
//! way, two saves at once and two data folders never send a key to another host. And what the
//! flag and a locked keychain do to reading it. Keys are compared, never formatted into a message.

use super::*;
use crate::remote_key_file::write_private;
use crate::remote_keys::{MemoryKeys, account_for};
use crate::remote_testing::{Spy, folder, hex_key, key, set_flag};
use std::collections::HashMap;

fn addr(text: &str) -> Address {
    parse_address(text).unwrap_or_else(|e| panic!("{text}: {e}"))
}

fn entry(origin: &str, seed: u8) -> Stored {
    Stored {
        origin: origin.into(),
        key: key(seed),
    }
}

fn on(dir: &Path, keys: Arc<dyn KeyStore>) -> Remote {
    set_flag(dir, true);
    Remote::new(dir, keys, Env::default())
}

#[test]
fn a_rewritten_address_file_gets_no_key() {
    let d = folder("bind-rewritten");
    let r = on(&d, Arc::new(MemoryKeys::default()));
    r.save(&addr("https://a.example"), Some(&key(1))).unwrap();
    assert!(matches!(r.keyed(), Ok(Some(_))));
    // Another program points the setting at its own host, or at another port or sub-domain.
    for other in [
        "https://evil.example",
        "https://a.example:8443",
        "https://www.a.example",
    ] {
        let text = format!("{{\"address\":\"{other}\"}}");
        std::fs::write(d.join(FILE_NAME), text).unwrap();
        let Resolved::Remote { address, source } = r.plan() else {
            panic!("{other} was not planned");
        };
        let why = r.key_for(&address, source).unwrap_err();
        assert!(why.contains("another address"), "{other}: {why}");
        assert!(
            !why.contains(&hex_key(1)),
            "{other}: the refusal shows the key"
        );
        assert!(r.keyed().is_err(), "{other}");
        assert!(r.key_saved().is_err(), "{other}");
    }
    // Put back, the pair is the same as before.
    std::fs::write(d.join(FILE_NAME), r#"{"address":"https://a.example"}"#).unwrap();
    assert!(
        matches!(r.keyed(), Ok(Some((a, k, _))) if a == addr("https://a.example") && k == key(1))
    );
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn two_saves_at_once_end_in_one_consistent_pair() {
    let d = folder("bind-threads");
    set_flag(&d, true);
    let keys: Arc<dyn KeyStore> = Arc::new(MemoryKeys::default());
    let (a, b) = (addr("https://a.example"), addr("https://b.example"));
    for round in 0..25 {
        let (ra, rb) = (
            Remote::new(&d, keys.clone(), Env::default()),
            Remote::new(&d, keys.clone(), Env::default()),
        );
        std::thread::scope(|scope| {
            scope.spawn(|| ra.save(&a, Some(&key(1))));
            scope.spawn(|| rb.save(&b, Some(&key(2))));
        });
        // One pair or a broken setting, never a key with the other's address.
        match ra.keyed() {
            Ok(Some((address, k, _))) => assert!(
                (address == a && k == key(1)) || (address == b && k == key(2)),
                "round {round}: a key was paired with the other's address"
            ),
            Ok(None) => panic!("round {round}: nothing was saved"),
            Err(_) => {}
        }
        let tmp = std::fs::read_dir(&d)
            .unwrap()
            .filter_map(Result::ok)
            .any(|e| e.path().extension().is_some_and(|x| x == "tmp"));
        assert!(!tmp, "round {round}: a temporary file was left");
    }
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn a_crash_between_the_two_writes_leaves_the_old_pair_or_a_broken_setting() {
    let d = folder("bind-crash");
    let keys = Arc::new(MemoryKeys::default());
    let r = on(&d, keys.clone());
    r.save(&addr("https://a.example"), Some(&key(1))).unwrap();
    let old_file = std::fs::read_to_string(d.join(FILE_NAME)).unwrap();

    // Stopped after staging the new address, before the keychain: the old pair, and a stray file.
    std::fs::write(
        d.join("remote.json.1.0.tmp"),
        r#"{"address":"https://b.example"}"#,
    )
    .unwrap();
    assert!(
        matches!(r.keyed(), Ok(Some((a, k, _))) if a == addr("https://a.example") && k == key(1))
    );

    // Stopped after the keychain, before the file moved: broken, and no key for either address.
    keys.set(&entry("https://b.example", 2)).unwrap();
    let why = r.keyed().unwrap_err();
    assert!(why.contains("another address"), "{why}");
    assert!(
        r.key_for(&addr("https://a.example"), Source::Saved)
            .is_err()
    );

    // The other order, the file moved and the keychain not yet: broken as well.
    keys.set(&entry("https://a.example", 1)).unwrap();
    std::fs::write(d.join(FILE_NAME), r#"{"address":"https://b.example"}"#).unwrap();
    assert!(r.keyed().unwrap_err().contains("another address"));
    std::fs::write(d.join(FILE_NAME), old_file).unwrap();
    assert!(r.keyed().is_ok());
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn a_failed_move_never_deletes_or_overwrites_an_entry_that_could_not_be_read() {
    let d = folder("bind-rollback");
    let spy = Arc::new(Spy::default());
    let r = on(&d, spy.clone());
    r.save(&addr("https://a.example"), Some(&key(1))).unwrap();
    // The file cannot be replaced (a folder sits in its place), and the keychain was unreadable
    // when the save looked at the old entry.
    std::fs::remove_file(d.join(FILE_NAME)).unwrap();
    std::fs::create_dir(d.join(FILE_NAME)).unwrap();
    spy.calls.lock().unwrap().clear();
    spy.failing_reads.store(1, Ordering::SeqCst);
    assert!(r.save(&addr("https://b.example"), Some(&key(2))).is_err());
    assert_eq!(spy.count("set"), 1, "the new entry only");
    assert_eq!(
        spy.count("delete"),
        0,
        "an entry that was not read was deleted"
    );
    let _ = std::fs::remove_dir_all(&d);
}

/// A keychain shared by two data folders' settings, as the OS's is, one entry per account.
struct Shared(Arc<Mutex<HashMap<String, Stored>>>, String);

impl KeyStore for Shared {
    fn get(&self) -> Result<Option<Stored>, String> {
        Ok(self.0.lock().unwrap().get(&self.1).cloned())
    }
    fn set(&self, entry: &Stored) -> Result<(), String> {
        self.0.lock().unwrap().insert(self.1.clone(), entry.clone());
        Ok(())
    }
    fn delete(&self) -> Result<(), String> {
        self.0.lock().unwrap().remove(&self.1);
        Ok(())
    }
}

#[test]
fn two_data_folders_keep_two_entries() {
    let (da, db) = (folder("bind-a"), folder("bind-b"));
    let map = Arc::new(Mutex::new(HashMap::new()));
    let remote = |dir: &Path| {
        set_flag(dir, true);
        let keys = Shared(map.clone(), account_for(dir));
        Remote::new(dir, Arc::new(keys), Env::default())
    };
    let (ra, rb) = (remote(&da), remote(&db));
    ra.save(&addr("https://a.example"), Some(&key(1))).unwrap();
    rb.save(&addr("https://a.example"), Some(&key(2))).unwrap();
    assert_eq!(map.lock().unwrap().len(), 2);
    // The same address in both: each folder has its own key.
    assert!(matches!(ra.keyed(), Ok(Some((_, k, _))) if k == key(1)));
    assert!(matches!(rb.keyed(), Ok(Some((_, k, _))) if k == key(2)));
    ra.clear().unwrap();
    assert_eq!(map.lock().unwrap().len(), 1);
    assert!(matches!(rb.keyed(), Ok(Some((_, k, _))) if k == key(2)));
    let _ = std::fs::remove_dir_all(&da);
    let _ = std::fs::remove_dir_all(&db);
}

#[test]
fn a_failing_keychain_read_is_tried_again_and_is_never_no_key() {
    let d = folder("bind-retry");
    let spy = Arc::new(Spy::default());
    let waits = Arc::new(Mutex::new(Vec::new()));
    let seen = waits.clone();
    let r = on(&d, spy.clone()).with_sleeper(Arc::new(move |wait| seen.lock().unwrap().push(wait)));
    let a = addr("https://a.example");
    r.save(&a, Some(&key(1))).unwrap();

    // Locked twice, then readable: the key, after two waits that grow.
    spy.failing_reads.store(2, Ordering::SeqCst);
    assert!(r.key_for(&a, Source::Saved).is_ok_and(|k| k == key(1)));
    let two = waits.lock().unwrap().clone();
    assert_eq!(two.len(), 2);
    assert!(two[0] < two[1]);

    // Locked for good: the keychain's own refusal after every wait, not "missing".
    waits.lock().unwrap().clear();
    spy.failing_reads.store(100, Ordering::SeqCst);
    let why = r.key_for(&a, Source::Saved).unwrap_err();
    assert!(
        why.contains("keychain refused") && !why.contains("missing"),
        "{why}"
    );
    assert_eq!(waits.lock().unwrap().len(), READ_BACKOFF.len());
    // An entry that is simply not there is not retried.
    spy.failing_reads.store(0, Ordering::SeqCst);
    spy.inner.delete().unwrap();
    waits.lock().unwrap().clear();
    assert!(
        r.key_for(&a, Source::Saved)
            .unwrap_err()
            .contains("missing")
    );
    assert!(waits.lock().unwrap().is_empty());
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn with_the_flag_off_nothing_is_read_and_clearing_still_works() {
    let d = folder("bind-flag");
    let spy = Arc::new(Spy::default());
    let file = d.join("key.txt");
    write_private(&file, hex_key(3));
    let env = Env {
        url: Some("https://env.example".into()),
        key_file: Some(file),
    };
    set_flag(&d, false);
    let r = Remote::new(&d, spy.clone(), env);
    assert_eq!(r.plan(), Resolved::Local);
    assert!(r.set_aside());
    // Neither source is read, whatever the setting says.
    let a = addr("https://env.example");
    assert_eq!(r.key_for(&a, Source::Saved), Err(FLAG_OFF.to_owned()));
    assert_eq!(r.key_for(&a, Source::Env), Err(FLAG_OFF.to_owned()));
    assert_eq!(spy.count("get"), 0, "the keychain was read");
    // The way back stays open.
    r.clear().unwrap();
    assert_eq!(spy.count("delete"), 1);
    let _ = std::fs::remove_dir_all(&d);
}
