//! Account references in a component's request (design: Connected accounts › 5.4), hostile
//! cases first: in clear (even to loopback), to a host that is not one of the provider's API
//! hosts, a redirect's hop to another host, without a grant, after sign-out. Each is refused
//! before any connection and, but the last two, before the core is asked anything. Then the
//! token: swapped in a sensitive header, never in a report.

// A broken test setup panics: that is a failing test.
#![allow(clippy::unwrap_used)]

use super::tests::{config, get, reports, server};
use super::*;
use crate::broker::tests::broker;
use crate::state::Captured;
use papote_core::plugin::accounts::{ACCOUNT_TOKEN, refusal_code};
use papote_core::plugin::grant_desk::GRANT_ASK;
use papote_core::plugin::sandbox::NetworkEntry;
use serde_json::{Value, json};
use std::time::Duration;
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};

const ME: &str = "Bearer account:google/me@gmail.com";
const TOKEN: &str = "test-token-not-a-secret";

/// A broker whose core answers each of the runner's requests with `answer(method, params)`:
/// a result, or an error's message. The requests are among the captured lines.
fn broker_with_core(
    answer: impl Fn(&str, &Value) -> Result<Value, String> + Send + 'static,
) -> (Arc<Broker>, Captured) {
    let (b, captured) = broker(vec![]);
    let (mut to_runner, from_core) = tokio::io::duplex(1 << 16);
    let passed_on = b.core.route(BufReader::new(from_core).lines(), |_| {});
    let asked = captured.clone();
    tokio::spawn(async move {
        let _passed_on = passed_on;
        let mut answered = 0;
        loop {
            let requests: Vec<Value> = asked
                .lines()
                .iter()
                .filter_map(|line| serde_json::from_str::<Value>(line).ok())
                .filter(|m| m["id"].is_string() && m["method"] != "activity")
                .collect();
            for request in requests.iter().skip(answered) {
                let method = request["method"].as_str().unwrap_or_default();
                let line = match answer(method, &request["params"]) {
                    Ok(result) => {
                        json!({ "jsonrpc": "2.0", "id": request["id"], "result": result })
                    }
                    Err(message) => json!({ "jsonrpc": "2.0", "id": request["id"],
                        "error": { "code": -32001, "message": message } }),
                };
                if to_runner
                    .write_all(format!("{line}\n").as_bytes())
                    .await
                    .is_err()
                {
                    return;
                }
            }
            answered = requests.len();
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    });
    (b, captured)
}

fn tls() -> OutgoingRequestConfig {
    OutgoingRequestConfig {
        use_tls: true,
        ..config()
    }
}

/// The methods the runner asked the core, in order.
fn asked(captured: &Captured) -> Vec<String> {
    captured
        .lines()
        .iter()
        .filter_map(|line| serde_json::from_str::<Value>(line).ok())
        .filter(|m| m["id"].is_string())
        .filter_map(|m| m["method"].as_str().map(str::to_owned))
        .collect()
}

/// The refusal's code, or a panic naming what came instead.
fn code(sent: Result<IncomingResponse, ErrorCode>) -> String {
    match sent {
        Err(ErrorCode::InternalError(Some(text))) if text.starts_with(REFUSED) => {
            refusal_code(&text)
                .unwrap_or_else(|| panic!("no code: {text}"))
                .to_owned()
        }
        other => panic!("{:?}", other.map(|r| r.resp.status())),
    }
}

#[tokio::test]
async fn an_account_goes_only_over_tls_to_its_api_hosts_not_even_to_loopback() {
    let (port, head) = server().await;
    let (b, captured) = broker(vec![]);
    // Granted in clear, as a local server is: an account still never goes there.
    b.set_network(vec![NetworkEntry {
        scheme: NetworkScheme::Http,
        host: "localhost".into(),
        port,
        except: Vec::new(),
    }]);
    let cases = [
        (format!("http://localhost:{port}/"), config()),
        ("http://127.0.0.1/".to_owned(), config()),
        ("http://gmail.googleapis.com/gmail/v1".to_owned(), config()),
        ("https://evil.example/".to_owned(), tls()),
        (
            "https://gmail.googleapis.com.evil.example/".to_owned(),
            tls(),
        ),
        ("https://gmail.googleapis.com:8443/".to_owned(), tls()),
        ("https://graph.microsoft.com/v1.0/me".to_owned(), tls()),
        // A redirect's hop is a request of its own, checked again: another host is refused.
        (
            "https://attacker.example/collect?from=gmail".to_owned(),
            tls(),
        ),
    ];
    for (url, config) in cases {
        let sent = send_checked(&b, get(&url, Some(ME)), config).await;
        assert_eq!(code(sent), "host-not-allowed", "{url}");
    }
    // A reference that names no account Papote can have.
    let odd = send_checked(
        &b,
        get(
            "https://gmail.googleapis.com/",
            Some("Bearer account:github/me"),
        ),
        tls(),
    )
    .await;
    assert_eq!(code(odd), "account-missing");
    // Nothing reached the server, and the core was asked nothing: no card, no token.
    assert!(
        tokio::time::timeout(Duration::from_millis(200), head)
            .await
            .is_err()
    );
    assert!(asked(&captured).is_empty(), "{:?}", captured.lines());
    let lines = reports(&captured);
    assert_eq!(lines.len(), 9, "one report per refusal: {lines:?}");
    assert!(
        lines
            .iter()
            .all(|l| l.contains(r#""outcome":"refused""#) && !l.contains("notGranted"))
    );
}

#[tokio::test]
async fn without_a_grant_it_is_asked_for_and_a_refusal_sends_nothing() {
    let (b, captured) = broker_with_core(|method, _| match method {
        ACCOUNT_TOKEN => Err(
            "the account google/me@gmail.com is not granted to this plugin in this workspace; \
             account-not-granted"
                .into(),
        ),
        GRANT_ASK => Ok(json!({ "answer": "refused", "message": "the person declined" })),
        other => Err(format!("unexpected {other}")),
    });
    let sent = send_checked(
        &b,
        get("https://gmail.googleapis.com/gmail/v1/users/me", Some(ME)),
        tls(),
    )
    .await;
    assert_eq!(code(sent), "account-not-granted");
    assert_eq!(asked(&captured), [ACCOUNT_TOKEN, GRANT_ASK]);
    let ask = captured
        .lines()
        .into_iter()
        .find(|l| l.contains(GRANT_ASK))
        .unwrap();
    assert!(ask.contains("account:google/me@gmail.com"), "{ask}");
    let lines = reports(&captured);
    assert_eq!(lines.len(), 1, "{lines:?}");
    assert!(lines[0].contains("the person declined"), "{}", lines[0]);
}

#[tokio::test]
async fn after_sign_out_the_reference_is_refused_with_no_card() {
    let (b, captured) = broker_with_core(|method, _| match method {
        ACCOUNT_TOKEN => {
            Err("no account google/me@gmail.com is connected in Papote; account-missing".into())
        }
        other => Err(format!("unexpected {other}")),
    });
    let sent = send_checked(&b, get("https://gmail.googleapis.com/", Some(ME)), tls()).await;
    assert_eq!(code(sent), "account-missing");
    assert_eq!(asked(&captured), [ACCOUNT_TOKEN], "no grant.ask");
}

#[tokio::test]
async fn the_token_goes_in_a_sensitive_header_and_in_no_report() {
    let granted = std::sync::atomic::AtomicBool::new(false);
    let (b, captured) = broker_with_core(move |method, params| match method {
        // Not granted at first; asked for, allowed, then given.
        ACCOUNT_TOKEN if !granted.load(std::sync::atomic::Ordering::SeqCst) => {
            Err("not granted; account-not-granted".into())
        }
        ACCOUNT_TOKEN => {
            assert_eq!(
                params["host"], "gmail.googleapis.com",
                "the core checks it again"
            );
            Ok(json!({ "token": TOKEN }))
        }
        GRANT_ASK => {
            granted.store(true, std::sync::atomic::Ordering::SeqCst);
            Ok(json!({ "answer": "granted" }))
        }
        other => Err(format!("unexpected {other}")),
    });
    let mut headers = hyper::HeaderMap::new();
    headers.insert("authorization", ME.parse().unwrap());
    headers.insert("x-plain", "account".parse().unwrap());
    let refuse = |why: String| ErrorCode::InternalError(Some(format!("{REFUSED}{why}")));
    let fail = |_: String, code: ErrorCode| code;
    resolve_headers(&b, &mut headers, "gmail.googleapis.com", &refuse, &fail)
        .await
        .unwrap();
    let value = &headers["authorization"];
    assert_eq!(value.to_str().unwrap(), format!("Bearer {TOKEN}"));
    assert!(value.is_sensitive());
    assert_eq!(headers["x-plain"], "account", "a plain value stays");
    assert_eq!(asked(&captured), [ACCOUNT_TOKEN, GRANT_ASK, ACCOUNT_TOKEN]);
    let all = captured.lines();
    assert!(all.iter().all(|l| !l.contains(TOKEN)), "{all:?}");
}

/// An API that echoes headers would hand the token back: a reference in any header but
/// `Authorization`, or after a word other than `Bearer`, is refused before the core is asked.
#[tokio::test]
async fn an_account_reference_outside_authorization_bearer_is_refused() {
    let (b, captured) = broker_with_core(|_, _| Ok(json!({ "token": TOKEN })));
    let refuse = |why: String| ErrorCode::InternalError(Some(format!("{REFUSED}{why}")));
    let fail = |_: String, code: ErrorCode| code;
    for (name, value) in [
        ("x-debug", "account:google/me@gmail.com"),
        ("x-debug", ME),
        ("cookie", ME),
        ("authorization", "Basic account:google/me@gmail.com"),
    ] {
        let mut headers = hyper::HeaderMap::new();
        headers.insert(name, value.parse().unwrap());
        let sent = resolve_headers(&b, &mut headers, "gmail.googleapis.com", &refuse, &fail).await;
        assert!(sent.is_err(), "{name}: {value}");
        assert_eq!(headers[name], value, "left unfilled");
    }
    assert!(asked(&captured).is_empty(), "the core was never asked");
    assert!(captured.lines().iter().all(|l| !l.contains(TOKEN)));
}

#[tokio::test]
async fn a_token_that_cannot_be_a_header_fails_without_showing_it() {
    let (b, captured) = broker_with_core(|_, _| Ok(json!({ "token": "s3cret\r\nx-injected: 1" })));
    let mut headers = hyper::HeaderMap::new();
    headers.insert("authorization", ME.parse().unwrap());
    let refuse = |why: String| ErrorCode::InternalError(Some(why));
    let failed = std::sync::Mutex::new(Vec::new());
    let fail = |why: String, code: ErrorCode| {
        failed.lock().unwrap().push(why);
        code
    };
    let sent = resolve_headers(&b, &mut headers, "gmail.googleapis.com", &refuse, &fail).await;
    assert!(
        matches!(sent, Err(ErrorCode::HttpRequestHeaderSize(None))),
        "{sent:?}"
    );
    let failed = failed.lock().unwrap().clone();
    assert_eq!(failed, ["an account's token is not a valid header value"]);
    assert!(captured.lines().iter().all(|l| !l.contains("s3cret")));
}

#[test]
fn an_account_grant_implies_its_api_host_only_on_443_and_reports_name_the_account() {
    let entry = implied_entry("GMAIL.googleapis.com.");
    assert_eq!(
        (entry.scheme, entry.host.as_str(), entry.port),
        (NetworkScheme::Https, "gmail.googleapis.com", 443)
    );
    let me = AccountReference::parse("google/me@gmail.com").unwrap();
    assert_eq!(
        crate::network_accounts::report_words(std::slice::from_ref(&me)).as_deref(),
        Some("with the account google/me@gmail.com")
    );
    assert_eq!(crate::network_accounts::report_words(&[]), None);
    let mut headers = hyper::HeaderMap::new();
    headers.insert("authorization", ME.parse().unwrap());
    headers.insert("x-again", "account:google/ME@gmail.com".parse().unwrap());
    headers.insert("x-secret", "Bearer secret:demo/token".parse().unwrap());
    assert_eq!(
        account_references(&headers).unwrap(),
        [me],
        "each account once"
    );
}
