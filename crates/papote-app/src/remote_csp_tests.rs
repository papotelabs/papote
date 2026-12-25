use super::*;
use crate::remote::Source;
use crate::remote_address::parse_address;

const STATIC: &str = "default-src 'self'; connect-src 'self' ipc: http://ipc.localhost ws://127.0.0.1:*; img-src 'self' data: https:; frame-ancestors 'none'";

fn remote(url: &str) -> Resolved {
    Resolved::Remote {
        address: parse_address(url).unwrap(),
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
fn a_remote_backend_gives_up_the_local_sidecars_websocket_and_nothing_else() {
    let conf: serde_json::Value = serde_json::from_str(include_str!("../tauri.conf.json")).unwrap();
    let shipped = conf["app"]["security"]["csp"].as_str().unwrap();
    let csp = for_backend(shipped, &remote("https://example.com"));
    assert!(!csp.contains("ws://127.0.0.1"), "{csp}");
    assert!(connect_src(&csp).ends_with(" wss://example.com"), "{csp}");
    // Every other directive of the shipped policy, as it is (the media one of a dev build too).
    let others = |text: &str| -> Vec<String> {
        text.split(';')
            .map(|d| d.trim().to_owned())
            .filter(|d| !d.starts_with("connect-src"))
            .collect()
    };
    assert_eq!(others(&csp), others(shipped));
    assert!(csp.contains("media-src 'self' data:"));
    // A local backend keeps its own websocket.
    assert!(for_backend(shipped, &Resolved::Local).contains("ws://127.0.0.1:*"));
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
    // A relative XDG_DATA_HOME is ignored, as Tauri ignores it (it is read on Linux only).
    let relative = |name: &str| match name {
        "XDG_DATA_HOME" => Some(OsString::from("data")),
        other => vars(other),
    };
    assert_eq!(data_dir(relative), data_dir(vars));
    assert_eq!(data_dir(|_| None), None);
}

/// The folder found before the app exists is the one Tauri gives the setup (`app_data_dir`),
/// apart from the identifier the setup's `flavour::release_folder` maps back.
#[test]
fn the_data_folder_agrees_with_the_one_tauri_gives() {
    use tauri::Manager;
    use tauri::test::{mock_builder, mock_context, noop_assets};
    let Some(ours) = data_dir(|name| std::env::var_os(name)) else {
        return;
    };
    let app = mock_builder()
        .build(mock_context(noop_assets()))
        .unwrap_or_else(|e| panic!("{e}"));
    // Tauri's rule: the platform's data folder, then the identifier.
    let base = app.path().data_dir().unwrap_or_else(|e| panic!("{e}"));
    let theirs = app.path().app_data_dir().unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(theirs, base.join(&app.config().identifier));
    let mut ours = ours;
    if cfg!(debug_assertions) {
        assert!(ours.ends_with("dev"));
        ours.pop();
    }
    assert_eq!(ours, base.join(crate::flavour::RELEASE_IDENTIFIER));
}

#[test]
fn what_is_planned_before_the_app_is_built_is_the_address_only() {
    let startup = Startup {
        dir: None,
        running: remote("https://example.com"),
    };
    // No key is part of it: the plan holds an address and where it came from.
    assert!(matches!(
        startup.running,
        Resolved::Remote {
            source: Source::Saved,
            ..
        }
    ));
    assert!(!format!("{startup:?}").to_lowercase().contains("key"));
}
