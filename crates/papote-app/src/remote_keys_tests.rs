use super::*;
use crate::remote_testing::{folder, hex_key, key};

#[test]
fn the_account_is_named_after_the_data_folder() {
    let a = folder("keys-a");
    let b = folder("keys-b");
    let account = account_for(&a);
    assert!(account.starts_with("access-key@"));
    assert_eq!(account.len(), "access-key@".len() + 16);
    assert!(
        account["access-key@".len()..]
            .bytes()
            .all(|c| c.is_ascii_hexdigit())
    );
    assert_ne!(account, account_for(&b), "two folders share an entry");
    // The same folder by another way is the same entry; a folder not made yet has its own.
    assert_eq!(account, account_for(&a.join(".")));
    assert_eq!(account_for(&a.join("later")), account_for(&a.join("later")));
    assert_ne!(account_for(&a.join("later")), account);
    let _ = std::fs::remove_dir_all(&a);
    let _ = std::fs::remove_dir_all(&b);
}

#[test]
fn an_entry_holds_the_origin_with_the_key_and_reads_back() {
    let entry = Stored {
        origin: "https://example.com:8443".into(),
        key: key(1),
    };
    let bytes = entry.encode();
    let text = String::from_utf8(bytes.to_vec()).unwrap_or_default();
    assert!(text.contains("\"origin\":\"https://example.com:8443\""));
    assert_eq!(Stored::decode(&bytes), Ok(entry));
}

#[test]
fn an_entry_that_is_not_a_key_and_an_origin_is_refused_without_repeating_it() {
    let good = hex_key(2);
    let mut longer = good.clone();
    longer.push('g');
    for bad in [
        // The old shape: the key alone.
        good.clone(),
        "{}".to_owned(),
        format!("{{\"key\":\"{good}\"}}"),
        "{\"origin\":\"https://example.com\"}".to_owned(),
        format!("{{\"origin\":\"https://example.com\",\"key\":\"{longer}\"}}"),
        format!("{{\"origin\":7,\"key\":\"{good}\"}}"),
        String::new(),
    ] {
        let why = Stored::decode(bad.as_bytes()).unwrap_err();
        assert_eq!(why, NOT_A_KEY);
    }
    assert!(Stored::decode(&[0xff, 0xfe]).is_err());
}

#[test]
fn the_debug_text_of_an_entry_hides_the_key() {
    let shown = format!(
        "{:?}",
        Stored {
            origin: "https://example.com".into(),
            key: key(3),
        }
    );
    assert!(!shown.contains(&hex_key(3)));
}
