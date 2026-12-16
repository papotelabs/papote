//! The broker end to end: the runner binary with the test component, whose `fetch`, `run` and
//! `secret` tools reach the network, a program and a secret only as the grant says, each use
//! reported to the core as an `activity` notification.

// Test helpers panic on a broken setup: that is a failing test, as an unwrap in a #[test] is.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use crate::common;

use common::{Lab, Runner, is_error, text};
use papote_core::plugin::sandbox::{GrantedProgram, NetworkEntry, NetworkScheme};
use serde_json::{Value, json};
use std::path::PathBuf;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;

/// A server on loopback that answers each request with `hello`.
async fn server() -> u16 {
    let listener = TcpListener::bind(("127.0.0.1", 0)).await.unwrap();
    let port = listener.local_addr().unwrap().port();
    tokio::spawn(async move {
        loop {
            let (mut s, _) = listener.accept().await.unwrap();
            tokio::spawn(async move {
                let mut head = Vec::new();
                let mut buf = [0u8; 1024];
                while !head.windows(4).any(|w| w == b"\r\n\r\n") {
                    match s.read(&mut buf).await {
                        Ok(0) | Err(_) => return,
                        Ok(n) => head.extend_from_slice(&buf[..n]),
                    }
                }
                let _ = s
                    .write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 5\r\n\r\nhello")
                    .await;
            });
        }
    });
    port
}

/// A server on loopback that answers each request with the value of its `authorization` header.
async fn authorization_echo() -> u16 {
    let listener = TcpListener::bind(("127.0.0.1", 0)).await.unwrap();
    let port = listener.local_addr().unwrap().port();
    tokio::spawn(async move {
        loop {
            let (mut s, _) = listener.accept().await.unwrap();
            tokio::spawn(async move {
                let mut head = Vec::new();
                let mut buf = [0u8; 1024];
                while !head.windows(4).any(|w| w == b"\r\n\r\n") {
                    match s.read(&mut buf).await {
                        Ok(0) | Err(_) => return,
                        Ok(n) => head.extend_from_slice(&buf[..n]),
                    }
                }
                let head = String::from_utf8_lossy(&head).into_owned();
                let value = head
                    .lines()
                    .filter_map(|line| line.split_once(": "))
                    .find(|(name, _)| name.eq_ignore_ascii_case("authorization"))
                    .map_or("", |(_, value)| value);
                let answer = format!(
                    "HTTP/1.1 200 OK\r\nContent-Length: {}\r\n\r\n{value}",
                    value.len()
                );
                let _ = s.write_all(answer.as_bytes()).await;
            });
        }
    });
    port
}

/// The platform shell, granted as `sh`, and the arguments that print `$PATH`'s value.
fn shell() -> (GrantedProgram, Vec<&'static str>) {
    if cfg!(windows) {
        let root = std::env::var("SystemRoot").unwrap_or_else(|_| r"C:\Windows".into());
        let program = GrantedProgram {
            name: "sh".into(),
            path: Some(PathBuf::from(format!(r"{root}\System32\cmd.exe"))),
        };
        (program, vec!["/D", "/C", "echo %PATH%"])
    } else {
        let program = GrantedProgram {
            name: "sh".into(),
            path: Some(PathBuf::from("/bin/sh")),
        };
        (program, vec!["-c", "echo $PATH"])
    }
}

/// The `activity` notifications seen so far.
fn activities(r: &Runner) -> Vec<&Value> {
    r.notifications
        .iter()
        .filter(|n| n["method"] == "activity")
        .map(|n| &n["params"])
        .collect()
}

#[tokio::test]
async fn an_access_the_grant_does_not_list_waits_for_the_core_and_is_refused_as_it_says() {
    let port = server().await;
    let lab = Lab::new();
    let mut r = Runner::start(&lab.config()).await;
    let url = json!({ "url": format!("http://localhost:{port}/x") });

    // The core says nobody can be asked: refused as before, and reported as a refusal a grant
    // would cure (`notGranted`), which raises the sandbox's own card.
    let got = r.tool("fetch", url.clone()).await;
    assert!(is_error(&got), "{got}");
    assert_eq!(r.grant_asks, [format!("network:http://localhost:{port}")]);
    let cured = activities(&r)
        .iter()
        .filter(|a| a["notGranted"] == true)
        .count();
    assert_eq!(cured, 1, "{:?}", activities(&r));

    // The core answers: refused by the person. The message reaches the plugin, and no card of
    // the sandbox's own follows.
    r.grant_answer = json!({ "answer": "refused", "message": "blocked by the person: x" });
    let got = r.tool("fetch", url.clone()).await;
    assert!(is_error(&got), "{got}");
    assert!(text(&got).contains("blocked by the person: x"), "{got}");
    let cured = activities(&r)
        .iter()
        .filter(|a| a["notGranted"] == true)
        .count();
    assert_eq!(
        cured,
        1,
        "a refusal that was answered raises no card: {:?}",
        activities(&r)
    );
    assert_eq!(r.grant_asks.len(), 2);

    // The program and the secret are asked the same way.
    r.tool("run", json!({ "program": "git" })).await;
    r.tool("secret", json!({ "id": "token" })).await;
    assert_eq!(r.grant_asks[2], "program:git");
    assert!(r.grant_asks[3].ends_with("/token"), "{:?}", r.grant_asks);
    r.stop().await;
}

/// A program the core says is granted that the runner still does not list (an optional one the
/// last detection did not find, so with no recorded path) is missing, never refused: no card a
/// grant cannot cure, and the person is told to detect again.
#[tokio::test]
async fn a_granted_program_left_unlisted_is_missing_not_refused() {
    let lab = Lab::new();
    let mut r = Runner::start(&lab.config()).await;
    r.grant_answer = json!({ "answer": "granted" });

    let got = r.tool("run", json!({ "program": "rg" })).await;
    assert!(is_error(&got), "{got}");
    assert!(text(&got).contains("ProgramMissing"), "{got}");
    assert_eq!(r.grant_asks, ["program:rg"]);
    let refused = activities(&r)
        .iter()
        .filter(|a| a["notGranted"] == true)
        .count();
    assert_eq!(refused, 0, "no refusal card: {:?}", activities(&r));
    let missing = activities(&r)
        .iter()
        .any(|a| a["target"] == "rg" && a["outcome"] == "failed");
    assert!(missing, "{:?}", activities(&r));
    r.stop().await;
}

/// "The call waits, with its timeout paused" (wiki: Plugin sandbox › Refusals and the card): a
/// person who takes longer than the call's limit over the card does not end the call, and the
/// component keeps its state.
#[tokio::test]
async fn a_question_to_the_person_pauses_the_calls_timeout() {
    let port = server().await;
    let lab = Lab::new();
    let mut config = lab.config();
    config.limits.tool_call_ms = 800;
    let mut r = Runner::start(&config).await;
    assert_eq!(text(&r.tool("count", json!({})).await), "1");

    r.grant_answer = json!({ "answer": "refused", "message": "declined by the person" });
    r.grant_delay = std::time::Duration::from_millis(2500);
    let url = json!({ "url": format!("http://localhost:{port}/x") });
    let got = r.tool("fetch", url).await;
    assert!(is_error(&got), "the call was ended instead: {got}");
    assert!(text(&got).contains("declined by the person"), "{got}");

    r.grant_delay = std::time::Duration::ZERO;
    assert_eq!(
        text(&r.tool("count", json!({})).await),
        "2",
        "the component was restarted, its state lost"
    );
    // A loop still ends at the limit: only the question is not counted.
    let spun = r.tool("spin", json!({})).await;
    assert_eq!(spun["error"]["data"]["reason"], "timeout", "{spun}");
    r.stop().await;
}

/// `Bearer secret:<plugin>/<id>` written by the component: the server gets the word and the
/// value, another plugin's secret is refused, and no report or log line holds the value. (The
/// component reads it here only because this server echoes it.)
#[tokio::test]
async fn a_secret_after_a_scheme_word_is_resolved_for_the_component() {
    let port = authorization_echo().await;
    let lab = Lab::new();
    let mut config = lab.config();
    config.network = vec![NetworkEntry {
        scheme: NetworkScheme::Http,
        host: "localhost".into(),
        port,
        except: Vec::new(),
    }];
    config.secrets = vec!["token".into()];
    let mut r = Runner::start(&config).await;
    r.secret = Some("s3cret".into());
    let url = format!("http://localhost:{port}/");

    let got = r
        .tool(
            "fetch",
            json!({ "url": url, "authorization": "Bearer secret:demo/token" }),
        )
        .await;
    assert_eq!(text(&got), "200|Bearer s3cret", "{got}; log: {}", r.log());
    let foreign = r
        .tool(
            "fetch",
            json!({ "url": url, "authorization": "Bearer secret:other/token" }),
        )
        .await;
    assert!(
        text(&foreign).contains("belongs to another plugin"),
        "{foreign}"
    );

    let seen: Vec<String> = activities(&r)
        .iter()
        .map(|a| format!("{} {}", a["interface"], a["outcome"]))
        .collect();
    assert_eq!(
        seen,
        [
            r#""secrets" "allowed""#,
            r#""http" "allowed""#,
            r#""secrets" "refused""#
        ]
    );
    assert!(
        r.notifications
            .iter()
            .all(|n| !n.to_string().contains("s3cret")),
        "a secret's value is never reported"
    );
    assert!(!r.log().contains("s3cret"), "{}", r.log());
    r.stop().await;
}

#[tokio::test]
async fn network_programs_and_secrets_go_through_the_grant() {
    let port = server().await;
    let lab = Lab::new();
    let mut config = lab.config();
    config.network = vec![NetworkEntry {
        scheme: NetworkScheme::Http,
        host: "localhost".into(),
        port,
        except: Vec::new(),
    }];
    let (program, args) = shell();
    config.programs = vec![program.clone()];
    config.secrets = vec!["token".into()];
    let mut r = Runner::start(&config).await;
    r.secret = Some("s3cret".into());

    // wasi:http: the granted host answers, any other is refused with a readable message.
    let got = r
        .tool(
            "fetch",
            json!({ "url": format!("http://localhost:{port}/x") }),
        )
        .await;
    assert_eq!(text(&got), "200|hello", "{got}; log: {}", r.log());
    let refused = r
        .tool("fetch", json!({ "url": "http://example.org/" }))
        .await;
    assert!(is_error(&refused), "{refused}");
    assert!(
        text(&refused).contains("refused by the Papote sandbox"),
        "{refused}"
    );
    // A secret of another plugin in a header is refused before anything is sent.
    let foreign = r
        .tool(
            "fetch",
            json!({ "url": format!("http://localhost:{port}/"), "authorization": "secret:other/token" }),
        )
        .await;
    assert!(
        text(&foreign).contains("belongs to another plugin"),
        "{foreign}"
    );

    // papote:plugin/process: the granted program runs with PATH its own folder only, reported
    // when it starts and when it ends.
    let ran = r
        .tool("run", json!({ "program": "sh", "args": args }))
        .await;
    let folder = program
        .path
        .unwrap()
        .parent()
        .unwrap()
        .to_string_lossy()
        .into_owned();
    assert_eq!(text(&ran).trim(), format!("Some(0)|{folder}"), "{ran}");
    let not_granted = r.tool("run", json!({ "program": "git" })).await;
    assert!(text(&not_granted).contains("NotGranted"), "{not_granted}");

    // papote:plugin/secrets: the core is asked, while the component waits inside its call.
    let secret = r.tool("secret", json!({ "id": "token" })).await;
    assert_eq!(text(&secret), "s3cret", "{secret}");
    let undeclared = r.tool("secret", json!({ "id": "other" })).await;
    assert!(is_error(&undeclared), "{undeclared}");

    let seen = activities(&r);
    let summary: Vec<String> = seen
        .iter()
        .map(|a| format!("{} {} {}", a["interface"], a["outcome"], a["target"]))
        .collect();
    let expect = [
        ("http", "allowed"),
        ("http", "refused"),
        // A refused `secret:` header is one refusal, of the secret: not again of the request.
        ("secrets", "refused"),
        ("process", "allowed"),
        ("process", "allowed"),
        ("process", "refused"),
        ("secrets", "allowed"),
        ("secrets", "refused"),
    ];
    assert_eq!(seen.len(), expect.len(), "{summary:#?}");
    for (a, (interface, outcome)) in seen.iter().zip(expect) {
        assert_eq!(a["interface"], interface, "{summary:#?}");
        assert_eq!(a["outcome"], outcome, "{summary:#?}");
    }
    assert_eq!(seen[0]["bytes"], 5);
    assert!(
        r.notifications
            .iter()
            .all(|n| !n.to_string().contains("s3cret")),
        "a secret's value is never reported"
    );
    r.stop().await;
}
