use super::*;
use crate::resolve::Lookup;
use crate::test_pipe::{Reads, client, sent, write};
use papote_core::plugin::browser::{LogEntry, OriginRules};
use std::collections::HashMap;
use std::net::IpAddr;
use std::time::Duration;

/// A lookup answering from `table`; any other name does not resolve.
fn lookup(table: &[(&str, &str)]) -> Lookup {
    let table: HashMap<String, IpAddr> = table
        .iter()
        .map(|(n, a)| ((*n).to_owned(), a.parse().expect("an address")))
        .collect();
    Arc::new(move |name: String| {
        let found = table
            .get(&name)
            .map(|a| vec![*a])
            .ok_or_else(|| "no such name".to_owned());
        Box::pin(async move { found })
    })
}

fn event(method: &str, params: Value) -> Event {
    Event {
        method: method.into(),
        params,
    }
}

/// A request of the page's main frame paused: `kind` its resource type.
fn paused(id: &str, url: &str, kind: &str) -> Event {
    event(
        "Fetch.requestPaused",
        json!({ "requestId": id, "frameId": "MAIN", "resourceType": kind,
                "request": { "url": url, "method": "GET" } }),
    )
}

fn committed(url: &str) -> Event {
    event(
        "Page.frameNavigated",
        json!({ "frame": { "id": "MAIN", "url": url } }),
    )
}

/// The guard of an agent's page `PAGE` (no host listed), and its log.
fn agent_guard(client: &CdpClient, table: &[(&str, &str)]) -> (Guard, Arc<Mutex<PageLog>>) {
    let log = Arc::new(Mutex::new(PageLog::new()));
    let ward = Ward {
        client: client.clone(),
        access: Arc::new(Mutex::new(PageAccess::Limited(OriginRules::default()))),
        top: SharedTop::default(),
        log: log.clone(),
        resolver: Resolver::new(lookup(table)),
    };
    (Guard::new(ward, "PAGE", "MAIN"), log)
}

/// The decision the guard sent for the next request: its method and request id.
async fn decision(reads: &mut Reads) -> (String, String) {
    let command = sent(reads).await;
    assert_eq!(command["sessionId"], "PAGE");
    (
        command["method"].as_str().expect("a method").to_owned(),
        command["params"]["requestId"]
            .as_str()
            .expect("an id")
            .to_owned(),
    )
}

fn reasons(log: &Arc<Mutex<PageLog>>) -> Vec<String> {
    lock(log)
        .logs()
        .entries
        .into_iter()
        .filter_map(|e| match e {
            LogEntry::BlockedRequest { reason, .. } => Some(reason),
            _ => None,
        })
        .collect()
}

#[tokio::test]
async fn a_public_name_of_a_private_address_is_blocked_and_a_public_one_goes() {
    let (client, mut reads, _writes, _pumps) = client();
    let (mut guard, log) = agent_guard(
        &client,
        &[
            ("router.nip.io", "192.168.1.1"),
            ("cdn.example.com", "93.184.215.14"),
        ],
    );
    guard.on_event(&committed("http://localhost:1420/"));
    guard.on_event(&paused("1", "http://router.nip.io/admin", "XHR"));
    assert_eq!(
        decision(&mut reads).await,
        ("Fetch.failRequest".into(), "1".into())
    );
    assert!(
        reasons(&log)[0].contains("resolves to 192.168.1.1"),
        "{:?}",
        reasons(&log)
    );
    guard.on_event(&paused("2", "https://cdn.example.com/a.js", "Script"));
    assert_eq!(
        decision(&mut reads).await,
        ("Fetch.continueRequest".into(), "2".into())
    );
}

#[tokio::test]
async fn an_approved_public_page_does_not_reach_the_machines_services() {
    let (client, mut reads, _writes, _pumps) = client();
    let (mut guard, log) = agent_guard(&client, &[]);
    guard.on_event(&committed("https://evil.example/"));
    // Its fetch of Papote's server, and moving itself there.
    guard.on_event(&paused("1", "http://localhost:8080/system/llm", "Fetch"));
    assert_eq!(decision(&mut reads).await.0, "Fetch.failRequest");
    guard.on_event(&paused("2", "http://127.0.0.1:8080/system/llm", "Document"));
    assert_eq!(decision(&mut reads).await.0, "Fetch.failRequest");
    assert!(
        reasons(&log)[0].contains("is this machine"),
        "{:?}",
        reasons(&log)
    );
    // The agent's own open of its dev server goes, and so do that page's requests.
    lock(&guard.ward.top).opening = Some("localhost".into());
    guard.on_event(&paused("3", "http://localhost:1420/", "Document"));
    assert_eq!(decision(&mut reads).await.0, "Fetch.continueRequest");
    lock(&guard.ward.top).opening = None;
    guard.on_event(&committed("http://localhost:1420/"));
    guard.on_event(&paused("4", "http://127.0.0.1:8080/api", "Fetch"));
    assert_eq!(decision(&mut reads).await.0, "Fetch.continueRequest");
}

#[tokio::test]
async fn a_child_that_cannot_be_guarded_stays_paused_and_is_logged() {
    let (client, mut reads, mut writes, _pumps) = client();
    let (mut guard, log) = agent_guard(&client, &[]);
    guard.on_event(&event(
        "Target.attachedToTarget",
        json!({ "sessionId": "WORKER", "waitingForDebugger": true,
                "targetInfo": { "type": "worker", "url": "http://localhost:1420/w.js" } }),
    ));
    let enable = sent(&mut reads).await;
    assert_eq!(
        (enable["method"].as_str(), enable["sessionId"].as_str()),
        (Some("Fetch.enable"), Some("WORKER"))
    );
    write(
        &mut writes,
        json!({ "id": enable["id"], "error": { "code": -32601, "message": "not here" } }),
    )
    .await;
    // Logged blocked, and never resumed: nothing more is sent.
    let mut logged = false;
    for _ in 0..50 {
        logged = reasons(&log).iter().any(|r| r.contains("left paused"));
        if logged {
            break;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    assert!(logged, "{:?}", reasons(&log));
    let more = tokio::time::timeout(Duration::from_millis(200), sent(&mut reads)).await;
    assert!(more.is_err(), "nothing resumes it: {more:?}");
}
