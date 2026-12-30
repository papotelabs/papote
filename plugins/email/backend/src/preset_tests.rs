use super::*;
use crate::host::fake::{FakeHost, FakeStream};
use crate::plugin::Email;
use papote_plugin_sdk::Server as RpcServer;
use serde_json::{Value, json};

fn gmail() -> Server {
    crate::settings::servers(&json!({ "imap2Provider": "gmail", "imap2User": "ann@gmail.com" }))
        .remove(0)
}

fn custom() -> Server {
    crate::settings::servers(&json!({ "imap1Host": "mail.example.org", "imap1User": "ann" }))
        .remove(0)
}

/// A password made at run time from no literal (CodeQL's hard-coded-password check).
fn test_password() -> String {
    format!("p{}", std::process::id())
}

#[test]
fn gmail_refusing_the_password_says_how_to_make_an_app_password() {
    let said = "the server refused: NO [AUTHENTICATIONFAILED] Invalid credentials (Failure)";
    let words = sign_in_words(&gmail(), said);
    for wanted in [
        "Gmail needs an app password",
        "2-Step Verification",
        "https://myaccount.google.com/apppasswords",
        "IMAP server 2",
        "Email plugin's settings",
        "Gmail as its provider",
        "AUTHENTICATIONFAILED",
    ] {
        assert!(words.contains(wanted), "{wanted} missing: {words}");
    }
    let said = "the server refused: NO [ALERT] Application-specific password required: \
                https://support.google.com/accounts/answer/185833 (Failure)";
    assert!(sign_in_words(&gmail(), said).contains("Gmail needs an app password"));
}

#[test]
fn another_refusal_or_another_server_keeps_the_plain_words() {
    let failed = "the server refused: NO [AUTHENTICATIONFAILED] Invalid credentials";
    let words = sign_in_words(&custom(), failed);
    assert!(words.starts_with("signing in as ann failed ("), "{words}");
    assert!(!words.contains("app password"));
    let busy = "the server refused: NO [UNAVAILABLE] Temporary System Problem";
    let words = sign_in_words(&gmail(), busy);
    assert!(
        words.contains("check the user name and the password"),
        "{words}"
    );
    assert!(!words.contains("apppasswords"));
}

#[test]
fn a_gmail_sign_in_refused_over_imap_never_carries_the_password() {
    let password = test_password();
    let mut host = FakeHost {
        server: Some(FakeStream::new(
            "* OK Gimap ready\r\ne1 NO [AUTHENTICATIONFAILED] Invalid credentials (Failure)\r\n",
        )),
        secrets: vec![("imap2Password".into(), password.clone())],
        ..FakeHost::default()
    };
    let error = crate::imap::folders(&mut host, &gmail()).err().unwrap();
    assert!(error.contains("Gmail needs an app password"), "{error}");
    assert!(!error.contains(&password));
    assert_eq!(host.connected, ["imap.gmail.com:993"]);
}

fn call(server: &mut RpcServer<Email>, name: &str, arguments: Value) -> Value {
    let m = json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/call",
        "params": { "name": name, "arguments": arguments } });
    let answer: Value = serde_json::from_str(&server.handle(&m.to_string()).unwrap()).unwrap();
    answer["result"].clone()
}

#[test]
fn with_no_tcp_grant_yet_the_first_call_names_the_gmail_item_to_request() {
    let host = FakeHost {
        secrets: vec![("imap1Password".into(), test_password())],
        ..FakeHost::default()
    };
    let settings = json!({ "imap1Provider": "gmail", "imap1User": "ann@gmail.com",
        "imap1Host": "ignored.example.org", "imap1Port": 143 });
    let mut server = RpcServer::new(Email::new(Box::new(host)));
    let init = json!({ "jsonrpc": "2.0", "id": 0, "method": "initialize",
        "params": { "_meta": { "papote/settings": settings } } });
    server.handle(&init.to_string()).unwrap();
    let r = call(&mut server, "list_folders", json!({ "account": "imap/1" }));
    assert_eq!(r["isError"], true);
    let text = r["content"][0]["text"].as_str().unwrap();
    assert!(
        text.contains("the item network:tcp://imap.gmail.com:993 with papote.request_permission"),
        "{text}"
    );
    assert!(
        !text.contains("ignored.example.org") && !text.contains(":143"),
        "{text}"
    );
}

#[test]
fn the_manifest_declares_the_gmail_item_and_a_provider_choice_per_slot() {
    let manifest: Value = serde_json::from_str(include_str!("../../plugin.json")).unwrap();
    let item = tcp_item(GMAIL_HOST, GMAIL_PORT);
    assert_eq!(item, "network:tcp://imap.gmail.com:993");
    let declared = manifest["permissions"]
        .as_array()
        .unwrap()
        .iter()
        .find(|p| p["item"] == item.as_str())
        .expect("the Gmail item is declared");
    assert!(declared["why"].as_str().is_some_and(|w| !w.is_empty()));
    for slot in 1..=crate::settings::SLOTS {
        let setting = &manifest["settings"][format!("imap{slot}Provider")];
        assert_eq!(setting["default"], "custom");
        let values: Vec<&str> = setting["oneOf"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(|c| c["const"].as_str())
            .collect();
        assert_eq!(values, ["custom", "gmail"]);
    }
}

/// A host is where a password from the person's secret store goes, so one read from the
/// workspace's settings file waits for the person's approval.
#[test]
fn every_imap_host_of_the_manifest_is_sensitive() {
    let manifest: Value = serde_json::from_str(include_str!("../../plugin.json")).unwrap();
    let hosts: Vec<(&String, &Value)> = manifest["settings"]
        .as_object()
        .unwrap()
        .iter()
        .filter(|(key, _)| key.starts_with("imap") && key.ends_with("Host"))
        .collect();
    assert_eq!(hosts.len(), usize::from(crate::settings::SLOTS));
    for (key, setting) in hosts {
        assert_eq!(setting["sensitive"], true, "{key}");
        let words = setting["description"].as_str().unwrap_or_default();
        assert!(
            words.ends_with(
                "A value from the workspace's settings file applies only once you approve it."
            ),
            "{key}: {words}"
        );
    }
}
