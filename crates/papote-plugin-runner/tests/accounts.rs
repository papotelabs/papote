//! The person's connected accounts end to end (design: Connected accounts › 5.4, 5.5): the
//! runner binary with the test component. The component never gets a token: `account.token`
//! is refused before the core hears of it; an account reference in a request goes nowhere in
//! clear or to a host that is not its provider's API host, nothing asked of anyone; without a
//! grant the core is asked, then the grant, and a refusal sends nothing. `account.list` and
//! `account.ensure` reach the core, the latter with the message the runner serves.

// Test helpers panic on a broken setup: that is a failing test, as an unwrap in a #[test] is.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use crate::common;

use common::{Lab, Runner, is_error, text};
use serde_json::{Value, json};

const ME: &str = "Bearer account:google/me@gmail.com";

fn refused(code: &str) -> Value {
    json!({ "error": { "code": -32001,
        "message": format!("the account google/me@gmail.com cannot be used; {code}") } })
}

fn accounts(method: &str, params: Value) -> Value {
    json!({ "method": method, "params": params })
}

#[tokio::test]
async fn a_component_uses_an_account_only_through_the_runner_and_never_holds_its_token() {
    let lab = Lab::new();
    let mut r = Runner::start(&lab.config()).await;
    let listed = json!({ "accounts": [{ "account": "google/me@gmail.com", "provider": "google",
        "label": "Me", "scopes": ["gmail.readonly"], "status": "ready" }] });
    r.account_answers = vec![
        ("account.list".into(), json!({ "result": listed })),
        ("account.token".into(), refused("account-not-granted")),
        (
            "account.ensure".into(),
            json!({ "result": { "account": "google/me@gmail.com" } }),
        ),
    ];

    // The list reaches the core and comes back as it answered.
    let got = r
        .tool("accounts", accounts("account.list", json!({})))
        .await;
    assert!(!is_error(&got), "{got}");
    assert!(text(&got).contains("google/me@gmail.com"), "{got}");

    // A token is never handed to a component: refused before the core is asked.
    let token = r
        .tool(
            "accounts",
            accounts("account.token", json!({ "account": "google/me@gmail.com" })),
        )
        .await;
    assert!(
        is_error(&token) && text(&token).contains("never holds"),
        "{token}"
    );
    for odd in ["account.rejected", "secret.read"] {
        let refused = r.tool("accounts", accounts(odd, json!({}))).await;
        assert!(is_error(&refused), "{odd}: {refused}");
    }
    let asked: Vec<&str> = r
        .account_asks
        .iter()
        .filter_map(|a| a["method"].as_str())
        .collect();
    assert_eq!(asked, ["account.list"]);

    // An account goes nowhere in clear, not even to loopback, nor to a host that is not one of
    // its provider's API hosts (a redirect's hop to another host is such a request): refused
    // with nothing asked.
    for url in [
        "http://127.0.0.1:9/x",
        "http://gmail.googleapis.com/gmail/v1/users/me/profile",
        "https://attacker.example/collect",
        "https://gmail.googleapis.com:8443/x",
    ] {
        let fetched = r
            .tool("fetch", json!({ "url": url, "authorization": ME }))
            .await;
        assert!(
            is_error(&fetched) && text(&fetched).contains("; host-not-allowed"),
            "{url}: {fetched}"
        );
    }
    assert_eq!(r.account_asks.len(), 1, "no token asked");
    assert!(r.grant_asks.is_empty(), "no card");

    // To an API host over https, not granted: the core says so, the grant is asked for (nobody
    // can be asked here), and nothing is sent.
    let fetched = r
        .tool(
            "fetch",
            json!({ "url": "https://gmail.googleapis.com/gmail/v1/users/me/profile",
                    "authorization": ME }),
        )
        .await;
    assert!(
        is_error(&fetched) && text(&fetched).contains("; account-not-granted"),
        "{fetched}"
    );
    assert_eq!(r.grant_asks, ["account:google/me@gmail.com"]);
    let token_ask = &r.account_asks[1];
    assert_eq!(token_ask["method"], "account.token");
    assert_eq!(
        token_ask["params"],
        json!({ "account": "google/me@gmail.com", "host": "gmail.googleapis.com" })
    );

    // Signed out: missing, and no card.
    r.account_answers[1].1 = refused("account-missing");
    let fetched = r
        .tool(
            "fetch",
            json!({ "url": "https://gmail.googleapis.com/x", "authorization": ME }),
        )
        .await;
    assert!(text(&fetched).contains("; account-missing"), "{fetched}");
    assert_eq!(r.grant_asks.len(), 1);

    // `account.ensure` carries the id of the tools/call the runner serves, never the plugin's.
    let serving = r.next_id();
    let ensured = r
        .tool(
            "accounts",
            accounts(
                "account.ensure",
                json!({ "provider": "google", "serving": 99 }),
            ),
        )
        .await;
    assert!(text(&ensured).contains("google/me@gmail.com"), "{ensured}");
    let ensure = r.account_asks.last().unwrap();
    assert_eq!(ensure["method"], "account.ensure");
    assert_eq!(ensure["params"]["serving"], serving);
    assert_eq!(ensure["params"]["params"]["provider"], "google");

    // Every refused request was reported, the account named, no token anywhere.
    let reports: Vec<&Value> = r
        .notifications
        .iter()
        .filter(|n| n["method"] == "activity")
        .collect();
    assert!(reports.len() >= 6, "{reports:#?}");
    r.stop().await;
}
