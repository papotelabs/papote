use super::*;
use crate::remote_address::{AccessKey, parse_address};

const KEY: &str = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";
const OTHER_KEY: &str = "fedcba9876543210fedcba9876543210fedcba9876543210fedcba9876543210";

fn dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("papote-remote-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn key(text: &str) -> AccessKey {
    AccessKey::parse(text).unwrap()
}

fn remote(dir: &Path, env: Env) -> Remote {
    Remote::new(dir, Arc::new(MemoryKeys::default()), env)
}

#[test]
fn good_addresses_are_normalised() {
    for (text, https, wss) in [
        (
            "https://example.com",
            "https://example.com",
            "wss://example.com",
        ),
        (
            "HTTPS://Example.COM/",
            "https://example.com",
            "wss://example.com",
        ),
        (
            "https://example.com:8443",
            "https://example.com:8443",
            "wss://example.com:8443",
        ),
        (
            "  https://a-b.example.org:0443 ",
            "https://a-b.example.org:443",
            "wss://a-b.example.org:443",
        ),
        (
            "https://192.168.1.20:7420",
            "https://192.168.1.20:7420",
            "wss://192.168.1.20:7420",
        ),
        ("https://[::1]:9", "https://[::1]:9", "wss://[::1]:9"),
        ("https://localhost", "https://localhost", "wss://localhost"),
        (
            "https://xn--bcher-kva.example",
            "https://xn--bcher-kva.example",
            "wss://xn--bcher-kva.example",
        ),
    ] {
        let a = parse_address(text).unwrap_or_else(|e| panic!("{text}: {e}"));
        assert_eq!(
            (a.https(), a.wss()),
            (https.to_owned(), wss.to_owned()),
            "{text}"
        );
    }
}

#[test]
fn hostile_addresses_are_refused() {
    for bad in [
        "",
        "https://",
        "http://example.com",
        "ws://example.com",
        "wss://example.com",
        "javascript:alert(1)",
        "example.com",
        "//example.com",
        "file:///etc/passwd",
        "https://user@example.com",
        "https://user:pass@example.com",
        "https://example.com@evil.com",
        "https://example.com/path",
        "https://example.com//",
        "https://example.com/?a=1",
        "https://example.com?a=1",
        "https://example.com#frag",
        "https://example.com\\evil",
        "https://example.com%2f",
        "https://exa mple.com",
        "https://example.com\n/x",
        "https://exa\tmple.com",
        "https://bücher.example",
        "https://例え.jp",
        "https://example.com:0",
        "https://example.com:65536",
        "https://example.com:99999999999",
        "https://example.com:-1",
        "https://example.com:",
        "https://example.com:80a",
        "https://:443",
        "https://.example.com",
        "https://example..com",
        "https://-bad.example.com",
        "https://bad-.example.com",
        "https://under_score.example",
        "https://1.2.3",
        "https://0x7f.1",
        "https://2130706433",
        "https://010.0.0.1",
        "https://256.1.1.1",
        "https://0.0.0.0",
        "https://[::]",
        "https://[::1",
        "https://[::1]x",
        "https://[fe80::1%25eth0]",
        "https://example.com.123",
    ] {
        assert!(parse_address(bad).is_err(), "{bad:?} was accepted");
    }
    let long = format!("https://{}.example", "a".repeat(300));
    assert!(parse_address(&long).is_err());
    let label = format!("https://{}.example", "a".repeat(64));
    assert!(parse_address(&label).is_err());
}

#[test]
fn keys_have_the_server_shape() {
    for good in ["a".repeat(32), "0".repeat(128), KEY.to_owned()] {
        assert!(AccessKey::parse(&good).is_ok());
    }
    // Surrounding whitespace (a key file ends with a newline) is not part of the key.
    assert_eq!(AccessKey::parse(&format!("{KEY}\n")).unwrap().expose(), KEY);
    for bad in [
        String::new(),
        "a".repeat(31),
        "a".repeat(129),
        KEY.to_uppercase(),
        format!("{}g", &KEY[1..]),
        format!("{} {}", &KEY[..32], &KEY[32..]),
        "é".repeat(32),
    ] {
        assert!(AccessKey::parse(&bad).is_err());
    }
}

#[test]
fn no_debug_or_error_text_holds_the_key() {
    let k = key(KEY);
    assert!(!format!("{k:?}").contains(KEY));
    let resolved = Resolved::Remote {
        address: parse_address("https://example.com").unwrap(),
        key: k,
        source: Source::Saved,
    };
    assert!(!format!("{resolved:?}").contains(KEY));
    // A refusal never repeats what was typed (a key in the address box, a password in the URL).
    for text in [
        KEY.to_owned(),
        format!("https://{KEY}@example.com"),
        format!("https://{KEY}"),
    ] {
        let why = parse_address(&text).unwrap_err();
        assert!(!why.contains(KEY), "{why}");
    }
    let why = AccessKey::parse(&KEY.to_uppercase()).unwrap_err();
    assert!(!why.to_lowercase().contains(KEY));
    // A key file that is not a key: its path is named, never its content.
    let d = dir("errors");
    let file = d.join("key.txt");
    std::fs::write(&file, format!("{KEY}-not-a-key!")).unwrap();
    let env = Env {
        url: Some("https://example.com".into()),
        key_file: Some(file),
    };
    let Resolved::Broken(why) = remote(&d, env).resolve() else {
        panic!("a bad key file was accepted");
    };
    assert!(!why.contains(KEY), "{why}");
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn nothing_set_is_local() {
    let d = dir("local");
    assert_eq!(remote(&d, Env::default()).resolve(), Resolved::Local);
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn a_saved_setting_resolves_and_clears() {
    let d = dir("saved");
    let r = remote(&d, Env::default());
    let address = parse_address("https://example.com:8443").unwrap();
    r.save(&address, Some(&key(KEY))).unwrap();
    assert_eq!(
        r.resolve(),
        Resolved::Remote {
            address,
            key: key(KEY),
            source: Source::Saved
        }
    );
    // The key is in the keychain only.
    let file = std::fs::read_to_string(d.join(FILE_NAME)).unwrap();
    assert!(file.contains("https://example.com:8443") && !file.contains(KEY));
    // Without a key given, the saved one stays, for the same origin.
    let same = parse_address("HTTPS://Example.COM:8443/").unwrap();
    r.save(&same, None).unwrap();
    assert!(matches!(r.resolve(), Resolved::Remote { key: k, .. } if k == key(KEY)));
    r.clear().unwrap();
    assert_eq!(r.resolve(), Resolved::Local);
    assert!(!r.key_saved().unwrap());
    assert!(r.clear().is_ok(), "clearing nothing is no failure");
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn an_address_without_any_key_is_not_saved() {
    let d = dir("nokey");
    let r = remote(&d, Env::default());
    let address = parse_address("https://example.com").unwrap();
    assert!(r.save(&address, None).is_err());
    assert!(!d.join(FILE_NAME).exists());
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn a_saved_address_whose_key_is_gone_or_whose_file_is_damaged_is_broken_not_local() {
    let d = dir("broken");
    let r = remote(&d, Env::default());
    std::fs::write(d.join(FILE_NAME), r#"{"address":"https://example.com"}"#).unwrap();
    assert!(matches!(r.resolve(), Resolved::Broken(_)));
    for bad in [
        "not json",
        r#"{"address":"http://example.com"}"#,
        r#"{"address":7}"#,
    ] {
        std::fs::write(d.join(FILE_NAME), bad).unwrap();
        assert!(matches!(r.resolve(), Resolved::Broken(_)), "{bad}");
    }
    std::fs::write(d.join(FILE_NAME), "{}").unwrap();
    assert_eq!(r.resolve(), Resolved::Local);
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn the_environment_wins_over_the_saved_setting() {
    let d = dir("env");
    let file = d.join("key.txt");
    std::fs::write(&file, format!("{OTHER_KEY}\r\n")).unwrap();
    let env = Env {
        url: Some("https://env.example".into()),
        key_file: Some(file.clone()),
    };
    let r = remote(&d, env);
    r.save(
        &parse_address("https://saved.example").unwrap(),
        Some(&key(KEY)),
    )
    .unwrap();
    assert_eq!(
        r.resolve(),
        Resolved::Remote {
            address: parse_address("https://env.example").unwrap(),
            key: key(OTHER_KEY),
            source: Source::Env
        }
    );
    // A bad environment is an error, never a quiet fall back to the saved setting or the sidecar.
    for env in [
        Env {
            url: Some("http://env.example".into()),
            key_file: Some(file.clone()),
        },
        Env {
            url: Some("https://env.example".into()),
            key_file: None,
        },
        Env {
            url: Some("https://env.example".into()),
            key_file: Some(d.join("missing")),
        },
        Env {
            url: Some("https://env.example".into()),
            key_file: Some(d.clone()),
        },
    ] {
        let r = Remote { env, ..r.clone() };
        assert!(matches!(r.resolve(), Resolved::Broken(_)));
    }
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn a_key_file_that_is_big_or_not_text_is_refused() {
    let d = dir("keyfile");
    let big = d.join("big");
    std::fs::write(&big, "a".repeat(5000)).unwrap();
    assert!(read_key_file(&big).is_err());
    let bin = d.join("bin");
    std::fs::write(&bin, [0xff, 0xfe, 0x00]).unwrap();
    assert!(read_key_file(&bin).is_err());
    let bom = d.join("bom");
    std::fs::write(&bom, format!("\u{feff}{KEY}")).unwrap();
    assert_eq!(read_key_file(&bom).unwrap().expose(), KEY);
    let _ = std::fs::remove_dir_all(&d);
}
