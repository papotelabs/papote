//! The remote backend setting, fed hostile input: addresses and keys typed or read from a file,
//! the environment and the saved file in every unusable state, and what the launch answer and the
//! status never say. Secrets are asserted on with `contains` and a fixed message, never formatted
//! into one.

use super::*;
use crate::boot_commands::LaunchAnswer;
use crate::remote_address::{AccessKey, parse_address};
use crate::remote_commands::{Active, RemoteState, status};

const KEY: &str = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";
const OTHER: &str = "fedcba9876543210fedcba9876543210fedcba9876543210fedcba9876543210";

fn folder(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("papote-hostile-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn env_of(url: Option<&str>, key_file: Option<PathBuf>) -> Env {
    Env {
        url: url.map(str::to_owned),
        key_file,
    }
}

fn resolve_env(dir: &Path, url: &str, file: PathBuf) -> Resolved {
    Remote::new(
        dir,
        Arc::new(MemoryKeys::default()),
        env_of(Some(url), Some(file)),
    )
    .resolve()
}

#[test]
fn more_hostile_addresses_are_refused() {
    let many = format!("https://{}", ["a"; 130].join("."));
    for bad in [
        "https:/example.com",
        "https:example.com",
        "https://example.com/.",
        "https://[::1]:",
        "https://[]",
        "https://[::1]]",
        "https://[::1]:80:90",
        "https://[::ffff:1.2.3.4",
        "https://[example.com]",
        "https://[1.2.3.4]",
        "https://[::]:443",
        "https://a:b:c",
        "https://example.com:\u{0663}",
        "https://ex\u{200b}ample.com",
        "https://exam\0ple.com",
        "https://example.com\r\nHost: evil",
        "https://example.com.",
        "https://localhost.",
        "https://0",
        "https://1.2.3.4.5",
        "https://1.2.3.4.",
        "https://01.2.3.4",
        "https://1.2.3.256",
        "https://a.0x1",
        "https://a.0X1",
        "https://a.1",
        "https://xn--",
        "https://a b",
        "https://a%20b",
        "https://example.com:+443",
        "https://example.com: 443",
        "https://example.com:4 43",
        "https://example.com:00000000443",
        "HTTPS:/\\example.com",
        "https://example.com\\@evil.com",
        "https://example.com;x",
        "https://example.com,evil.com",
        "https://*.example.com",
        "https://exa!mple.com",
        many.as_str(),
    ] {
        assert!(parse_address(bad).is_err(), "{bad:?} was accepted");
    }
}

#[test]
fn accepted_addresses_are_what_the_server_will_match() {
    // The app connects to `wss://host[:port]`; the server's Host is the same text, lowercase,
    // with no explicit default port when it is written without one.
    for (text, https) in [
        ("HTTPS://EXAMPLE.COM:8443", "https://example.com:8443"),
        ("https://Example.Com/", "https://example.com"),
        ("https://[::FFFF:1.2.3.4]:9", "https://[::ffff:1.2.3.4]:9"),
        ("https://[2001:0DB8:0:0:0:0:0:1]", "https://[2001:db8::1]"),
        ("https://127.0.0.1:1", "https://127.0.0.1:1"),
        ("https://a--b.example", "https://a--b.example"),
        (
            "https://xn--bcher-kva.example:65535",
            "https://xn--bcher-kva.example:65535",
        ),
    ] {
        let a = parse_address(text).unwrap_or_else(|e| panic!("{text}: {e}"));
        assert_eq!(a.https(), https, "{text}");
        assert_eq!(a.wss(), https.replacen("https", "wss", 1));
        // What is stored parses back to itself.
        assert_eq!(parse_address(&a.https()).unwrap(), a);
    }
}

#[test]
fn a_secret_pasted_in_the_wrong_box_is_never_repeated() {
    let wrong_boxes = [
        format!("https://{KEY}"),
        format!("https://x:{KEY}@example.com"),
        format!("https://example.com/?key={KEY}"),
        format!("https://example.com:{KEY}"),
        format!("https://example.com#{KEY}"),
        KEY.to_owned(),
    ];
    for text in wrong_boxes {
        let why = parse_address(&text).unwrap_err();
        assert!(
            !why.contains(KEY) && !why.contains(&KEY[..16]),
            "an address refusal repeats the input"
        );
    }
    // And the key box given an address or a key with a typo.
    for text in [
        "https://example.com".to_owned(),
        format!("{KEY}x"),
        format!("\"{KEY}\""),
        format!("key={KEY}"),
        format!("{}\u{200b}", KEY),
    ] {
        let why = AccessKey::parse(&text).unwrap_err();
        assert!(
            !why.contains(KEY) && !why.contains("example.com"),
            "a key refusal repeats the input"
        );
    }
}

#[test]
fn keys_with_odd_edges() {
    // CRLF, spaces, tabs and a final newline around a key are not part of it; a BOM is not
    // trimmed by the key itself (the file reader drops it).
    for good in [
        format!("{KEY}\r\n"),
        format!("  {KEY}\t"),
        format!("\n\n{KEY}\n\n"),
    ] {
        assert_eq!(AccessKey::parse(&good).unwrap().expose(), KEY);
    }
    for bad in [
        format!("\u{feff}{KEY}"),
        format!("{KEY}\n{KEY}"),
        format!("{KEY}\0"),
        format!("{} {}", &KEY[..32], &KEY[32..]),
        format!("0x{KEY}"),
        "٠".repeat(32),
        "ａ".repeat(32),
        "a".repeat(31) + "\u{2028}",
    ] {
        assert!(AccessKey::parse(&bad).is_err());
    }
    let long = "a".repeat(10_000_000);
    assert!(AccessKey::parse(&long).is_err());
}

#[test]
fn a_key_file_in_every_shape() {
    let d = folder("shapes");
    let write = |name: &str, bytes: &[u8]| {
        let p = d.join(name);
        std::fs::write(&p, bytes).unwrap();
        p
    };
    let ok = |bytes: &[u8]| {
        let p = write("k", bytes);
        read_key_file(&p).map(|k| k.expose().to_owned())
    };
    assert_eq!(ok(format!("{KEY}\r\n").as_bytes()).unwrap(), KEY);
    assert_eq!(
        ok(format!("\u{feff}{KEY}\r\n").as_bytes()).unwrap(),
        KEY,
        "BOM and CRLF"
    );
    assert_eq!(
        ok(format!("\u{feff}\r\n{KEY}").as_bytes()).unwrap(),
        KEY,
        "a blank line first"
    );
    // The limit is the file's size, whatever is in it: a key padded with spaces to 4096 bytes is
    // read, one byte more is not a key file.
    let padded = |n: usize| format!("{KEY}{}", " ".repeat(n - KEY.len()));
    assert_eq!(ok(padded(4096).as_bytes()).unwrap(), KEY);
    assert!(
        ok(padded(4097).as_bytes())
            .unwrap_err()
            .contains("not a key file")
    );
    for (name, bytes) in [
        ("empty", Vec::new()),
        ("blank", b"\r\n\r\n".to_vec()),
        ("two keys", format!("{KEY}\n{OTHER}\n").into_bytes()),
        ("key then a comment", format!("{KEY} # prod\n").into_bytes()),
        ("quoted", format!("\"{KEY}\"").into_bytes()),
        ("assignment", format!("PAPOTE_KEY={KEY}").into_bytes()),
        ("upper case", KEY.to_uppercase().into_bytes()),
        (
            "UTF-16 with BOM",
            [
                &[0xff, 0xfe][..],
                &KEY.encode_utf16()
                    .flat_map(u16::to_le_bytes)
                    .collect::<Vec<_>>(),
            ]
            .concat(),
        ),
        ("double BOM", format!("\u{feff}\u{feff}{KEY}").into_bytes()),
        (
            "NUL inside",
            format!("{}\0{}", &KEY[..32], &KEY[32..]).into_bytes(),
        ),
        ("not UTF-8", vec![0xc3, 0x28]),
        ("too short", b"abcdef".to_vec()),
        ("129 hex", "a".repeat(129).into_bytes()),
    ] {
        let why = ok(&bytes).expect_err(name);
        assert!(
            !why.contains(KEY) && !why.contains(OTHER),
            "{name}: the error shows the file's text"
        );
    }
    // The path is named; a folder, a missing file and an unreadable name are refused.
    let why = read_key_file(&d).unwrap_err();
    assert!(why.contains("not a key file") && why.contains("papote-hostile-shapes"));
    assert!(
        read_key_file(&d.join("missing"))
            .unwrap_err()
            .contains("could not be read")
    );
    assert!(read_key_file(Path::new("")).is_err());
    assert!(read_key_file(Path::new("\0")).is_err());
    let _ = std::fs::remove_dir_all(&d);
}

/// A key file that cannot be read: another program holds it exclusively (Windows) or it has no
/// read permission (Unix).
#[cfg(any(windows, unix))]
#[test]
fn an_unreadable_key_file_is_broken_and_never_falls_back_to_local() {
    let d = folder("unreadable");
    let file = d.join("key.txt");
    std::fs::write(&file, KEY).unwrap();
    #[cfg(windows)]
    let _hold = {
        use std::os::windows::fs::OpenOptionsExt;
        // Share mode 0: nobody else may open it while this handle lives.
        std::fs::OpenOptions::new()
            .read(true)
            .share_mode(0)
            .open(&file)
            .unwrap()
    };
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o000)).unwrap();
        // A process allowed everything (root) reads it anyway: nothing to test then.
        if std::fs::read(&file).is_ok() {
            let _ = std::fs::remove_dir_all(&d);
            return;
        }
    }
    let Resolved::Broken(why) = resolve_env(&d, "https://example.com", file) else {
        panic!("an unreadable key file was not an error");
    };
    assert!(why.contains(ENV_URL) && !why.contains(KEY), "{why}");
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn the_environment_in_every_odd_state() {
    let d = folder("env-odd");
    let file = d.join("key.txt");
    std::fs::write(&file, format!("{KEY}\n")).unwrap();
    let r = |env: Env| Remote::new(&d, Arc::new(MemoryKeys::default()), env);
    // A key file alone, with no address, changes nothing: the saved setting or local.
    assert_eq!(
        r(env_of(None, Some(file.clone()))).resolve(),
        Resolved::Local
    );
    // An address of only spaces is an address (a bad one), not "no address".
    for url in [
        "   ",
        "\t",
        " https://example.com/x ",
        "https://example.com/\n/",
    ] {
        let verdict = r(env_of(Some(url), Some(file.clone()))).resolve();
        assert!(matches!(verdict, Resolved::Broken(_)), "{url:?}");
    }
    // Every Broken says which variable it is about, and holds neither key.
    let why = |env: Env| match r(env).resolve() {
        Resolved::Broken(w) => w,
        other => panic!("not broken: {other:?}"),
    };
    assert!(why(env_of(Some("http://x.example"), Some(file.clone()))).starts_with(ENV_URL));
    assert!(why(env_of(Some("https://x.example"), None)).contains(ENV_KEY_FILE));
    let missing = why(env_of(Some("https://x.example"), Some(d.join("nope"))));
    assert!(missing.starts_with(ENV_URL) && !missing.contains(KEY));
    // The environment beats a saved setting that is itself broken, and a saved good one.
    std::fs::write(d.join("remote.json"), "garbage").unwrap();
    let env = env_of(Some("https://env.example"), Some(file.clone()));
    assert!(matches!(
        r(env).resolve(),
        Resolved::Remote {
            source: Source::Env,
            ..
        }
    ));
    // Without the environment, the garbage is a problem, not a quiet local.
    assert!(matches!(r(Env::default()).resolve(), Resolved::Broken(_)));
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn the_saved_file_in_every_odd_state() {
    let d = folder("saved-odd");
    let keys = Arc::new(MemoryKeys::default());
    keys.set(&AccessKey::parse(KEY).unwrap()).unwrap();
    let r = Remote::new(&d, keys.clone(), Env::default());
    let put = |text: &[u8]| std::fs::write(d.join("remote.json"), text).unwrap();
    // Usable: with a BOM (an editor on Windows), with unknown fields (one holding a key),
    // with the address in other case.
    for text in [
        "\u{feff}{\"address\":\"https://saved.example\"}".to_owned(),
        format!("{{\"address\":\"HTTPS://Saved.Example/\",\"key\":\"{OTHER}\"}}"),
        "  {\"address\":\"https://saved.example\"}\r\n".to_owned(),
    ] {
        put(text.as_bytes());
        match r.resolve() {
            Resolved::Remote {
                address,
                key,
                source,
            } => {
                assert_eq!(address.https(), "https://saved.example");
                assert_eq!(
                    key.expose(),
                    KEY,
                    "the key comes from the keychain, never the file"
                );
                assert_eq!(source, Source::Saved);
            }
            other => panic!("{text:?} gave {other:?}"),
        }
    }
    // Unusable, each said as a problem and none as local, none repeating the file's text.
    let tailed = format!("{{\"address\":\"https://{KEY}\"}}");
    for text in [
        &b""[..],
        b"\"https://saved.example\"",
        b"{\"address\":null,\"address\":\"x\"}",
        b"{\"address\":\"\"}",
        b"{\"address\":\"http://saved.example\"}",
        b"{\"address\":\"https://u@saved.example\"}",
        b"{\"address\":[\"https://saved.example\"]}",
        b"\xff\xfe{\0",
        b"{\"address\":\"https://saved.example\"",
        tailed.as_bytes(),
    ] {
        put(text);
        let Resolved::Broken(why) = r.resolve() else {
            panic!("{:?} was not a problem", String::from_utf8_lossy(text));
        };
        assert!(!why.contains(KEY) && !why.contains(OTHER));
        let shown = status(&RemoteState {
            remote: r.clone(),
            running: Resolved::Local,
        });
        assert!(shown.problem.is_some(), "the status hides the problem");
    }
    // A big file is read (and refused) without trouble.
    put(&vec![b' '; 5_000_000]);
    assert!(matches!(r.resolve(), Resolved::Broken(_)));
    // A folder where the file should be is a problem, and clearing it is an error not a loop.
    std::fs::remove_file(d.join("remote.json")).unwrap();
    std::fs::create_dir(d.join("remote.json")).unwrap();
    assert!(matches!(r.resolve(), Resolved::Broken(_)));
    assert!(r.clear().is_err());
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn saving_never_leaves_a_key_in_a_file_or_a_half_written_one() {
    let d = folder("save");
    let keys = Arc::new(MemoryKeys::default());
    let r = Remote::new(&d, keys.clone(), Env::default());
    let address = parse_address("https://example.com").unwrap();
    let key = AccessKey::parse(KEY).unwrap();
    r.save(&address, Some(&key)).unwrap();
    // Saving over and over, with the other key, and from a read-only name beside it.
    r.save(&address, Some(&AccessKey::parse(OTHER).unwrap()))
        .unwrap();
    for entry in std::fs::read_dir(&d).unwrap() {
        let text = std::fs::read_to_string(entry.unwrap().path()).unwrap();
        assert!(
            !text.contains(KEY) && !text.contains(OTHER),
            "a key reached a file"
        );
    }
    assert!(
        !d.join("remote.json.tmp").exists(),
        "a temporary file was left"
    );
    assert!(matches!(r.resolve(), Resolved::Remote { key, .. } if key.expose() == OTHER));
    // A key store that fails stops the save before any address is written.
    struct Failing;
    impl KeyStore for Failing {
        fn get(&self) -> Result<Option<AccessKey>, String> {
            Err("The OS keychain refused: locked.".into())
        }
        fn set(&self, _: &AccessKey) -> Result<(), String> {
            Err("The OS keychain refused: locked.".into())
        }
        fn delete(&self) -> Result<(), String> {
            Err("The OS keychain refused: locked.".into())
        }
    }
    let d2 = folder("save-failing");
    let r2 = Remote::new(&d2, Arc::new(Failing), Env::default());
    assert!(r2.save(&address, Some(&key)).is_err());
    assert!(r2.save(&address, None).is_err());
    assert!(
        !d2.join("remote.json").exists(),
        "an address was saved without its key"
    );
    assert!(r2.clear().is_err());
    // A saved address with a locked keychain is a problem, not local.
    std::fs::write(
        d2.join("remote.json"),
        "{\"address\":\"https://example.com\"}",
    )
    .unwrap();
    assert!(matches!(r2.resolve(), Resolved::Broken(_)));
    let _ = std::fs::remove_dir_all(&d);
    let _ = std::fs::remove_dir_all(&d2);
}

#[test]
fn the_launch_answer_and_the_status_hold_the_key_only_where_it_must_be() {
    let address = parse_address("https://example.com:8443").unwrap();
    let running = Resolved::Remote {
        address,
        key: AccessKey::parse(KEY).unwrap(),
        source: Source::Env,
    };
    let answer = LaunchAnswer::remote(&running).unwrap().unwrap();
    let shown = format!("{answer:?}");
    assert!(!shown.contains(KEY) && shown.contains("wss://example.com:8443"));
    // The one place the key goes: the launch answer's own token, to the shell.
    let json = serde_json::to_string(&answer).unwrap();
    assert!(json.contains(KEY) && json.contains("\"url\":\"wss://example.com:8443\""));
    // A broken setting answers a sentence, a local one nothing.
    let broken = LaunchAnswer::remote(&Resolved::Broken("why".into())).unwrap();
    assert_eq!(broken.unwrap_err(), "why");
    assert!(LaunchAnswer::remote(&Resolved::Local).is_none());
    // The status never carries the key, in any state.
    let d = folder("status");
    // The flag on, as a remote running implies.
    std::fs::write(d.join("experimental.json"), "{\"remoteBackend\":true}").unwrap();
    let keys = Arc::new(MemoryKeys::default());
    keys.set(&AccessKey::parse(KEY).unwrap()).unwrap();
    let state = RemoteState {
        remote: Remote::new(&d, keys, env_of(None, None)),
        running,
    };
    let status = status(&state);
    let json = serde_json::to_string(&status).unwrap();
    assert!(!json.contains(KEY) && json.contains("\"keySet\":true"));
    assert_eq!(status.active, Active::Env);
    assert!(!format!("{status:?}").contains(KEY));
    let _ = std::fs::remove_dir_all(&d);
}
