use super::*;
use crate::remote::Source;
use crate::remote_address::{AccessKey, parse_address};

const STATIC: &str = "default-src 'self'; connect-src 'self' ipc: http://ipc.localhost ws://127.0.0.1:*; img-src 'self' data: https:; frame-ancestors 'none'";
const KEY: &str = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";

fn remote(url: &str) -> Resolved {
    Resolved::Remote {
        address: parse_address(url).unwrap(),
        key: AccessKey::parse(KEY).unwrap(),
        source: Source::Saved,
    }
}

fn connect_src(csp: &str) -> &str {
    csp.split(';')
        .map(str::trim)
        .find(|d| d.starts_with("connect-src"))
        .unwrap()
}

#[test]
fn the_shipped_policy_allows_no_wss_at_all() {
    let conf: serde_json::Value = serde_json::from_str(include_str!("../tauri.conf.json")).unwrap();
    let csp = conf["app"]["security"]["csp"].as_str().unwrap();
    assert!(!csp.contains("wss"), "{csp}");
    assert!(connect_src(csp).contains("ws://127.0.0.1:*"));
}

#[test]
fn a_local_or_unusable_backend_keeps_the_policy_as_it_is() {
    assert_eq!(for_backend(STATIC, &Resolved::Local), STATIC);
    assert_eq!(for_backend(STATIC, &Resolved::Broken("why".into())), STATIC);
    assert!(!for_backend(STATIC, &Resolved::Local).contains("wss"));
}

#[test]
fn a_remote_backend_adds_exactly_its_own_origin() {
    for (url, wss) in [
        ("https://example.com", "wss://example.com"),
        ("HTTPS://Example.COM:8443/", "wss://example.com:8443"),
        ("https://[::1]:9", "wss://[::1]:9"),
    ] {
        let csp = for_backend(STATIC, &remote(url));
        assert!(
            connect_src(&csp).ends_with(&format!(" {wss}")),
            "{url}: {csp}"
        );
        // One wss source, no wildcard, and no other directive touched.
        assert_eq!(csp.matches("wss").count(), 1, "{csp}");
        assert!(!csp.split_whitespace().any(|s| s == "wss:"), "{csp}");
        assert!(csp.contains("img-src 'self' data: https:; frame-ancestors 'none'"));
        assert!(csp.starts_with("default-src 'self'; connect-src 'self' ipc:"));
    }
}

#[test]
fn a_policy_without_connect_src_is_left_alone() {
    let csp = "default-src 'self'; img-src data:";
    assert_eq!(
        for_backend(csp, &remote("https://example.com")),
        "default-src 'self'; img-src data:"
    );
}

#[test]
fn the_data_folder_is_found_as_the_setup_finds_it() {
    let vars = |name: &str| match name {
        "APPDATA" => Some(OsString::from("C:/Users/x/AppData/Roaming")),
        "HOME" => Some(OsString::from("/home/x")),
        _ => None,
    };
    let dir = data_dir(vars).unwrap();
    assert!(dir.starts_with(if cfg!(windows) {
        "C:/Users/x/AppData/Roaming"
    } else if cfg!(target_os = "macos") {
        "/home/x/Library/Application Support"
    } else {
        "/home/x/.local/share"
    }));
    assert!(dir.ends_with(if cfg!(debug_assertions) {
        "app.papote/dev"
    } else {
        "app.papote"
    }));
    assert_eq!(data_dir(|_| None), None);
}
