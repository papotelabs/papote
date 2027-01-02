use super::*;
use crate::resolve::Lookup;
use crate::test_pipe::{Reads, Writes, client, sent, write};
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
        agent: AgentWindow::default(),
        webrtc: WebRtcOff::default(),
    };
    (Guard::new(ward, "PAGE", "MAIN"), log)
}

/// The guard of a page `PAGE` of `https://site.example/` with `access` and `window`.
fn guard_for(client: &CdpClient, access: PageAccess, window: &AgentWindow) -> Guard {
    let ward = Ward {
        client: client.clone(),
        access: Arc::new(Mutex::new(access)),
        top: SharedTop::default(),
        log: Arc::new(Mutex::new(PageLog::new())),
        resolver: Resolver::new(lookup(&[("site.example", "93.184.215.14")])),
        agent: window.clone(),
        webrtc: WebRtcOff::default(),
    };
    let mut guard = Guard::new(ward, "PAGE", "MAIN");
    guard.on_event(&committed("https://site.example/"));
    guard
}

/// A request paused with the headers the browser had given it.
fn paused_in(frame: &str, id: &str, kind: &str) -> Event {
    event(
        "Fetch.requestPaused",
        json!({ "requestId": id, "frameId": frame, "resourceType": kind,
                "request": { "url": "https://site.example/x", "method": "GET",
                    "headers": { "Accept": "text/html", "User-Agent": "Chrome/1",
                                 "papote-agent": "stale" } } }),
    )
}

/// The `Fetch.continueRequest` the guard sent next, as its params.
async fn continued(reads: &mut Reads) -> Value {
    let (command, method, _) = next(reads).await;
    assert_eq!(method, "Fetch.continueRequest");
    command["params"].clone()
}

/// The `name: value` pairs a continued request carries, `None` when it keeps its own headers.
fn headers_of(params: &Value) -> Option<Vec<(String, String)>> {
    let list = params.get("headers")?.as_array()?;
    Some(
        list.iter()
            .map(|h| {
                let text = |key: &str| h[key].as_str().expect("a string").to_owned();
                (text("name"), text("value"))
            })
            .collect(),
    )
}

fn tells(on: bool) -> PageAccess {
    PageAccess::Limited(OriginRules::default().with_tell_sites(on))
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
async fn a_trailing_dot_does_not_open_the_machine_to_a_public_page() {
    let (client, mut reads, _writes, _pumps) = client();
    let (mut guard, log) = agent_guard(&client, &[]);
    guard.on_event(&committed("https://evil.example/"));
    let post = event(
        "Fetch.requestPaused",
        json!({ "requestId": "2", "frameId": "MAIN", "resourceType": "XHR",
                "request": { "url": "http://localhost.:8080/system/llm", "method": "POST" } }),
    );
    guard.on_event(&paused("1", "http://localhost.:8080/system/llm", "Fetch"));
    guard.on_event(&post);
    guard.on_event(&paused("3", "http://localhost.:1420/", "Document"));
    let mut refused = Vec::new();
    for _ in 0..3 {
        refused.push(decision(&mut reads).await);
    }
    refused.sort();
    let failed = |id: &str| ("Fetch.failRequest".to_owned(), id.to_owned());
    assert_eq!(refused, vec![failed("1"), failed("2"), failed("3")]);
    assert!(
        reasons(&log).iter().all(|r| r.contains("is this machine")),
        "{:?}",
        reasons(&log)
    );
}

/// The target `session` of type `kind` attached to the page, paused.
fn attached(session: &str, kind: &str, url: &str) -> Event {
    event(
        "Target.attachedToTarget",
        json!({ "sessionId": session, "waitingForDebugger": true,
                "targetInfo": { "type": kind, "url": url } }),
    )
}

/// The next command the guard sent: its method and session.
async fn next(reads: &mut Reads) -> (Value, String, String) {
    let command = sent(reads).await;
    let method = command["method"].as_str().expect("a method").to_owned();
    let session = command["sessionId"].as_str().expect("a session").to_owned();
    (command, method, session)
}

/// Answers `command` with an empty result.
async fn answer(writes: &mut Writes, command: &Value) {
    write(writes, json!({ "id": command["id"], "result": {} })).await;
}

/// Answers `command` with the error the browser gives a method its target has not.
async fn not_found(writes: &mut Writes, command: &Value) {
    let message = format!(
        "'{}' wasn't found",
        command["method"].as_str().unwrap_or("")
    );
    write(
        writes,
        json!({ "id": command["id"], "error": { "code": -32601, "message": message } }),
    )
    .await;
}

/// Waits for the log to say a child was left paused, then checks nothing more is sent: the
/// child is never resumed.
async fn left_paused(log: &Arc<Mutex<PageLog>>, reads: &mut Reads) {
    let mut logged = false;
    for _ in 0..50 {
        logged = reasons(log).iter().any(|r| r.contains("left paused"));
        if logged {
            break;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    assert!(logged, "{:?}", reasons(log));
    let more = tokio::time::timeout(Duration::from_millis(200), sent(reads)).await;
    assert!(more.is_err(), "nothing resumes it: {more:?}");
}

#[tokio::test]
async fn a_frame_gets_fetch_and_the_auto_attach_before_it_runs() {
    let (client, mut reads, mut writes, _pumps) = client();
    let (mut guard, log) = agent_guard(&client, &[]);
    guard.on_event(&attached("FRAME", "iframe", "http://localhost:1420/f"));
    // Its requests bypass service workers (a worker of the person's would answer them unseen).
    for wanted in [
        "Fetch.enable",
        "Target.setAutoAttach",
        "Page.enable",
        "Network.enable",
        "Network.setBypassServiceWorker",
    ] {
        let (command, method, session) = next(&mut reads).await;
        assert_eq!((method.as_str(), session.as_str()), (wanted, "FRAME"));
        if method == "Network.setBypassServiceWorker" {
            assert_eq!(command["params"]["bypass"], true);
        }
        answer(&mut writes, &command).await;
    }
    // WebRTC is taken out of its documents (`crate::webrtc`) before it runs.
    let (command, method, session) = next(&mut reads).await;
    assert_eq!(
        (method.as_str(), session.as_str()),
        ("Page.addScriptToEvaluateOnNewDocument", "FRAME")
    );
    let reply = json!({ "id": command["id"], "result": { "identifier": "1" } });
    write(&mut writes, reply).await;
    let (_, method, session) = next(&mut reads).await;
    assert_eq!(
        (method.as_str(), session.as_str()),
        ("Runtime.runIfWaitingForDebugger", "FRAME")
    );
    assert!(reasons(&log).is_empty(), "{:?}", reasons(&log));
}

#[tokio::test]
async fn a_frame_that_cannot_be_guarded_stays_paused_and_is_logged() {
    let (client, mut reads, mut writes, _pumps) = client();
    let (mut guard, log) = agent_guard(&client, &[]);
    guard.on_event(&attached("FRAME", "iframe", "http://localhost:1420/f"));
    let (enable, method, session) = next(&mut reads).await;
    assert_eq!(
        (method.as_str(), session.as_str()),
        ("Fetch.enable", "FRAME")
    );
    not_found(&mut writes, &enable).await;
    left_paused(&log, &mut reads).await;
}

#[tokio::test]
async fn a_shared_worker_without_fetch_stays_paused_too() {
    // Only a dedicated worker's requests are paused on its frame's session.
    let (client, mut reads, mut writes, _pumps) = client();
    let (mut guard, log) = agent_guard(&client, &[]);
    guard.on_event(&attached(
        "SHARED",
        "shared_worker",
        "http://localhost:1420/s.js",
    ));
    let (enable, method, _) = next(&mut reads).await;
    assert_eq!(method, "Fetch.enable");
    not_found(&mut writes, &enable).await;
    left_paused(&log, &mut reads).await;
}

#[tokio::test]
async fn a_dedicated_worker_gets_only_the_auto_attach_and_runs() {
    // Its target has no `Fetch`: its requests are paused on the page's session, decided above.
    let (client, mut reads, mut writes, _pumps) = client();
    let (mut guard, log) = agent_guard(&client, &[]);
    guard.on_event(&attached(
        "WORKER",
        "worker",
        "blob:http://127.0.0.1:1430/ded72d65",
    ));
    let (command, method, session) = next(&mut reads).await;
    assert_eq!(
        (method.as_str(), session.as_str()),
        ("Target.setAutoAttach", "WORKER")
    );
    assert_eq!(command["params"], auto_attach());
    answer(&mut writes, &command).await;
    let (_, method, session) = next(&mut reads).await;
    assert_eq!(
        (method.as_str(), session.as_str()),
        ("Runtime.runIfWaitingForDebugger", "WORKER")
    );
    assert!(reasons(&log).is_empty(), "{:?}", reasons(&log));
}

#[tokio::test]
async fn a_dedicated_worker_whose_auto_attach_fails_stays_paused_and_is_logged() {
    // Its own workers would run unattached: it is not let go.
    let (client, mut reads, mut writes, _pumps) = client();
    let (mut guard, log) = agent_guard(&client, &[]);
    guard.on_event(&attached("WORKER", "worker", "http://localhost:1420/w.js"));
    let (command, method, _) = next(&mut reads).await;
    assert_eq!(method, "Target.setAutoAttach");
    not_found(&mut writes, &command).await;
    left_paused(&log, &mut reads).await;
}

#[tokio::test]
async fn an_agent_pages_main_document_load_tells_the_site() {
    let (client, mut reads, _writes, _pumps) = client();
    let mut guard = guard_for(&client, tells(true), &AgentWindow::default());
    guard.on_event(&paused_in("MAIN", "1", "Document"));
    let headers = headers_of(&continued(&mut reads).await).expect("the headers are sent");
    let own = |name: &str| {
        headers
            .iter()
            .find(|(n, _)| n == name)
            .map(|(_, v)| v.as_str())
    };
    assert_eq!(own("Papote-Agent"), Some("1"));
    // The browser's own headers go on, the User-Agent untouched; a stale one of ours is replaced.
    assert_eq!(own("User-Agent"), Some("Chrome/1"));
    assert_eq!(own("Accept"), Some("text/html"));
    let ours = headers
        .iter()
        .filter(|(n, _)| n.eq_ignore_ascii_case("papote-agent"));
    assert_eq!(ours.count(), 1, "{headers:?}");
}

#[tokio::test]
async fn only_the_main_frames_document_carries_it() {
    let (client, mut reads, _writes, _pumps) = client();
    let mut guard = guard_for(&client, tells(true), &AgentWindow::default());
    for (frame, kind) in [
        ("MAIN", "Script"),
        ("MAIN", "XHR"),
        ("MAIN", "Fetch"),
        ("MAIN", "Image"),
        ("MAIN", "Stylesheet"),
        ("CHILD", "Document"),
    ] {
        guard.on_event(&paused_in(frame, "1", kind));
        let params = continued(&mut reads).await;
        assert_eq!(headers_of(&params), None, "{frame} {kind}");
        assert_eq!(params["requestId"], "1");
    }
}

#[tokio::test]
async fn with_the_setting_off_no_load_tells_the_site() {
    let (client, mut reads, _writes, _pumps) = client();
    let window = AgentWindow::default();
    // An agent's own page, and a lent tab while an agent acts on it.
    let _acting = window.begin_call(&client, "TAB", true).await;
    for access in [tells(false), PageAccess::lent("a.test", false)] {
        let mut guard = guard_for(&client, access, &window);
        guard.on_event(&paused_in("MAIN", "1", "Document"));
        assert_eq!(headers_of(&continued(&mut reads).await), None);
    }
}

#[tokio::test]
async fn a_shared_tab_tells_only_for_what_the_agent_does() {
    let (client, mut reads, _writes, _pumps) = client();
    let window = AgentWindow::with_grace(Duration::ZERO);
    let mut guard = guard_for(&client, PageAccess::lent("a.test", true), &window);
    // The person's own navigation: no agent acts.
    guard.on_event(&paused_in("MAIN", "1", "Document"));
    assert_eq!(headers_of(&continued(&mut reads).await), None);
    // An agent's action under way: its navigation is marked, a sub-resource is not.
    let acting = window.begin_call(&client, "PAGE", true).await;
    guard.on_event(&paused_in("MAIN", "2", "Document"));
    assert!(headers_of(&continued(&mut reads).await).is_some());
    guard.on_event(&paused_in("MAIN", "3", "XHR"));
    assert_eq!(headers_of(&continued(&mut reads).await), None);
    // The action over: the person's next navigation is not.
    drop(acting);
    guard.on_event(&paused_in("MAIN", "4", "Document"));
    assert_eq!(headers_of(&continued(&mut reads).await), None);
    // And the person's own page never tells, even while an agent's action runs on another.
    let _acting = window.begin_call(&client, "PAGE", true).await;
    let mut person = guard_for(&client, PageAccess::Unrestricted, &window);
    person.on_event(&paused_in("MAIN", "5", "Document"));
    assert_eq!(headers_of(&continued(&mut reads).await), None);
}
