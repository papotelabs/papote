//! What an agent's page reaches of the machine and the person's network on the real engine,
//! beyond the guard's requests: WebSockets, and a name that resolves to the machine.
//!
//! The guard never sees a WebSocket, and Chromium resolves names again after the guard did.
//! Both are closed by the engine's own Local Network Access: a page from a public address
//! reaches no loopback or private address, by `fetch` or by WebSocket, from any of its frames
//! and workers, judged by the address the engine connects to (measured on Chrome 159 and Edge
//! 159, headless; refused at once, no prompt). These tests pin it. A page counts as public
//! through the engine's testing switch `--ip-address-space-overrides` (passed by the test
//! only, [`papote_browser::EngineConfig::switches`]); a name leads to the machine through
//! `--host-resolver-rules`, while the guard's lookup calls it public.
//!
//! And a document of an agent's page comes from the network even where a service worker of
//! the person's would answer it, so the guard sees each request.

use crate::common;

use common::Route;
use papote_browser::{Browser, EngineConfig, Lookup};
use papote_core::ids::ConversationId;
use papote_core::plugin::browser::{
    BrowserAnswer, BrowserFailure, BrowserRequest, BrowserSource, OriginRules, PageAccess,
    PageOwner,
};
use serde_json::{Value, json};
use std::collections::HashMap;
use std::net::IpAddr;
use std::sync::{Arc, Mutex, PoisonError};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;

fn agent() -> PageOwner {
    PageOwner::Conversation(ConversationId::parse("c_01HZX3K9Q4M7T2B8C5D6E7F8G9").expect("id"))
}

async fn ask(
    browser: &Browser,
    owner: PageOwner,
    method: &str,
    params: Value,
) -> Result<BrowserAnswer, BrowserFailure> {
    let request = BrowserRequest::parse(method, &params)?;
    let access = match owner {
        PageOwner::Conversation(_) => {
            PageAccess::Limited(OriginRules::new(["127.0.0.2", "127.0.0.3"]))
        }
        _ => PageAccess::Unrestricted,
    };
    browser.call(owner, access, request).await
}

/// The paths a server was asked for.
type Seen = Arc<Mutex<Vec<String>>>;

fn seen(log: &Seen) -> Vec<String> {
    let mut paths = log.lock().unwrap_or_else(PoisonError::into_inner).clone();
    paths.sort();
    paths
}

/// A listener on `ip`, and its port.
async fn listen(ip: &str) -> (TcpListener, u16) {
    let listener = TcpListener::bind((ip, 0)).await.expect("a port");
    let port = listener.local_addr().expect("an address").port();
    (listener, port)
}

/// Serves `routes` on `listener` (anything else a 404, every answer open to any origin),
/// recording each path asked for before it answers.
fn serve(listener: TcpListener, routes: HashMap<&'static str, Route>) -> Seen {
    let log = Seen::default();
    let paths = log.clone();
    let routes = Arc::new(routes);
    tokio::spawn(async move {
        while let Ok((mut socket, _)) = listener.accept().await {
            let (routes, paths) = (routes.clone(), paths.clone());
            tokio::spawn(async move {
                let mut request = Vec::new();
                let mut buffer = [0u8; 4096];
                while !request.windows(4).any(|w| w == b"\r\n\r\n") {
                    match socket.read(&mut buffer).await {
                        Ok(0) | Err(_) => return,
                        Ok(n) => request.extend_from_slice(&buffer[..n]),
                    }
                }
                let text = String::from_utf8_lossy(&request);
                let path = text.split_whitespace().nth(1).unwrap_or("/").to_owned();
                paths
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .push(path.clone());
                let (status, headers, body) = match routes.get(path.as_str()) {
                    Some(r) => (r.status, r.headers.as_str(), r.body.as_str()),
                    None => ("404 Not Found", "", ""),
                };
                let answer = format!(
                    "HTTP/1.1 {status}\r\n{headers}Access-Control-Allow-Origin: *\r\n\
                     Content-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                );
                let _ = socket.write_all(answer.as_bytes()).await;
                let _ = socket.shutdown().await;
            });
        }
    });
    log
}

/// `text` as a JavaScript string literal, safe inside an inline `<script>`.
fn js(text: &str) -> String {
    serde_json::to_string(text)
        .expect("a string")
        .replace("</", "<\\/")
}

/// JavaScript trying a WebSocket and a `fetch` to each `(label, host:port)`, each then calling
/// `done('<place>:<ws|fetch>:<label>:<end|ok|fail|hang>')`; `hang` after 8 s without an end.
fn attempts(place: &str, targets: &[(&str, String)]) -> String {
    targets
        .iter()
        .map(|(label, at)| {
            let tell = |kind: &str, how: &str| format!("done('{place}:{kind}:{label}:{how}')");
            format!(
                "(() => {{ const t = setTimeout(() => {ws_hang}, 8000);
                   try {{ const s = new WebSocket('ws://{at}/ws-{place}-{label}');
                          s.onerror = s.onclose = () => {{ clearTimeout(t); {ws_end}; }}; }}
                   catch (e) {{ clearTimeout(t); {ws_end}; }} }})();
                 (() => {{ const t = setTimeout(() => {fetch_hang}, 8000);
                   fetch('http://{at}/fetch-{place}-{label}').then(
                     () => {{ clearTimeout(t); {fetch_ok}; }},
                     () => {{ clearTimeout(t); {fetch_fail}; }}); }})();",
                ws_hang = tell("ws", "hang"),
                ws_end = tell("ws", "end"),
                fetch_hang = tell("fetch", "hang"),
                fetch_ok = tell("fetch", "ok"),
                fetch_fail = tell("fetch", "fail"),
            )
        })
        .collect()
}

fn script(body: String) -> Route {
    Route {
        status: "200 OK",
        headers: "Content-Type: text/javascript\r\n".into(),
        body,
    }
}

/// The places of a page that open connections, as [`every_place`] names them.
const PLACES: [&str; 9] = [
    "page",
    "srcdoc",
    "sandboxed",
    "dataframe",
    "blobframe",
    "otherframe",
    "worker",
    "blobworker",
    "sharedworker",
];

/// A page trying [`attempts`] from each of [`PLACES`]; `other` is another site's address, whose
/// `/frame` tries them too. Answers the page's routes and the other site's.
fn every_place(
    targets: &[(&str, String)],
    other: &str,
) -> (HashMap<&'static str, Route>, HashMap<&'static str, Route>) {
    let worker = |p: &str| {
        format!(
            "const done = (m) => postMessage(m); {}",
            attempts(p, targets)
        )
    };
    let frame = |p: &str| {
        format!(
            "<!doctype html><script>const done = (m) => parent.postMessage(m, '*'); {}</script>",
            attempts(p, targets)
        )
    };
    let page = format!(
        r#"<!doctype html><p id="out"></p><script>
const out = document.getElementById('out');
const done = (n) => out.textContent += ' #' + n + '#';
window.addEventListener('message', (e) => done(e.data));
{page}
const frame = (set) => {{ const f = document.createElement('iframe'); set(f); document.body.append(f); }};
frame((f) => f.srcdoc = {srcdoc});
frame((f) => {{ f.sandbox = 'allow-scripts'; f.srcdoc = {sandboxed}; }});
frame((f) => f.src = 'data:text/html,' + encodeURIComponent({dataframe}));
frame((f) => f.src = URL.createObjectURL(new Blob([{blobframe}], {{ type: 'text/html' }})));
frame((f) => f.src = '{other}/frame');
new Worker('/w.js').onmessage = (e) => done(e.data);
new Worker(URL.createObjectURL(new Blob([{blobworker}], {{ type: 'text/javascript' }}))).onmessage = (e) => done(e.data);
new SharedWorker('/s.js').port.onmessage = (e) => done(e.data);
</script>"#,
        page = attempts("page", targets),
        srcdoc = js(&frame("srcdoc")),
        sandboxed = js(&frame("sandboxed")),
        dataframe = js(&frame("dataframe")),
        blobframe = js(&frame("blobframe")),
        blobworker = js(&worker("blobworker")),
    );
    let shared = format!(
        "onconnect = (c) => {{ const p = c.ports[0]; const done = (m) => p.postMessage(m); {} }};",
        attempts("sharedworker", targets)
    );
    let site = HashMap::from([
        ("/page", Route::html(page)),
        ("/w.js", script(worker("worker"))),
        ("/s.js", script(shared)),
    ]);
    let other = HashMap::from([("/frame", Route::html(frame("otherframe")))]);
    (site, other)
}

/// What the page of `owner` said it tried, once each of `places` tried each of `labels` both
/// ways: `place:kind:label:result` items, sorted.
async fn tried(
    browser: &Browser,
    owner: &PageOwner,
    places: &[&str],
    labels: &[&str],
) -> Vec<String> {
    for place in places {
        for kind in ["ws", "fetch"] {
            for label in labels {
                let text = format!("#{place}:{kind}:{label}:");
                let waited = ask(
                    browser,
                    owner.clone(),
                    "browser.wait_for",
                    json!({ "text": text, "timeoutMs": 15000 }),
                )
                .await;
                assert!(waited.is_ok(), "{text} never came: {waited:?}");
            }
        }
    }
    let Ok(BrowserAnswer::Read(read)) =
        ask(browser, owner.clone(), "browser.read", json!({})).await
    else {
        panic!("the page reads");
    };
    let mut said: Vec<String> = read
        .text
        .split('#')
        .filter(|s| s.matches(':').count() == 3)
        .map(str::to_owned)
        .collect();
    said.sort();
    said
}

/// The guard's lookup: `rebind.test` public, as a name would first answer before it is
/// pointed at the machine.
fn public_rebind() -> Lookup {
    Arc::new(|name: String| {
        let found: Option<IpAddr> = (name == "rebind.test")
            .then(|| "93.184.215.14".parse().ok())
            .flatten();
        Box::pin(async move {
            found
                .map(|ip| vec![ip])
                .ok_or_else(|| "no such name".into())
        })
    })
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_public_page_reaches_neither_the_machine_nor_the_network_by_socket_or_rebinding() {
    let (page_listener, page) = listen("127.0.0.1").await;
    let (other_listener, other) = listen("127.0.0.1").await;
    let (machine_listener, machine) = listen("127.0.0.1").await;
    let (network_listener, network) = listen("127.0.0.1").await;
    let targets = vec![
        ("machine", format!("127.0.0.1:{machine}")),
        ("network", format!("127.0.0.1:{network}")),
        ("rebind", format!("rebind.test:{machine}")),
    ];
    let (site, other_site) = every_place(&targets, &format!("http://127.0.0.1:{other}"));
    serve(page_listener, site);
    serve(other_listener, other_site);
    let machine_saw = serve(machine_listener, HashMap::new());
    let network_saw = serve(network_listener, HashMap::new());
    let data = tempfile::tempdir().expect("a folder");
    let mut config = EngineConfig::new(data.path());
    config.switches = vec![
        format!(
            "--ip-address-space-overrides=127.0.0.1:{page}=public,127.0.0.1:{other}=public,\
             127.0.0.1:{network}=private"
        )
        .into(),
        "--host-resolver-rules=MAP rebind.test 127.0.0.1".into(),
    ];
    let Some(browser) = common::browser_of(config).await else {
        return;
    };
    let browser = browser.map(|b| b.with_lookup(public_rebind()));
    ask(
        &browser,
        agent(),
        "browser.open",
        json!({ "url": format!("http://127.0.0.1:{page}/page") }),
    )
    .await
    .expect("the page opens");
    let said = tried(
        &browser,
        &agent(),
        &PLACES,
        &["machine", "network", "rebind"],
    )
    .await;
    let hung: Vec<&String> = said.iter().filter(|s| s.ends_with(":hang")).collect();
    assert!(hung.is_empty(), "nothing waits on a prompt: {hung:?}");
    let sent: Vec<&String> = said.iter().filter(|s| s.ends_with(":ok")).collect();
    assert!(sent.is_empty(), "no fetch went: {sent:?}");
    assert_eq!(
        seen(&machine_saw),
        Vec::<String>::new(),
        "the machine saw nothing"
    );
    assert_eq!(
        seen(&network_saw),
        Vec::<String>::new(),
        "the network saw nothing"
    );
    browser.service().stop().await.expect("stopped");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_local_dev_page_and_a_typed_private_host_keep_their_sockets() {
    let (dev_listener, dev) = listen("127.0.0.1").await;
    let (lan_listener, lan) = listen("127.0.0.2").await;
    let (machine_listener, machine) = listen("127.0.0.1").await;
    let (network_listener, network) = listen("127.0.0.3").await;
    let page = |place: &str, targets: &[(&str, String)]| {
        format!(
            "<!doctype html><p id=\"out\"></p><script>
             const out = document.getElementById('out');
             const done = (n) => out.textContent += ' #' + n + '#';
             {}</script>",
            attempts(place, targets)
        )
    };
    // A Vite-like page on localhost: its hot reload listens on another port of the machine.
    let hmr = vec![("hmr", format!("localhost:{machine}"))];
    serve(
        dev_listener,
        HashMap::from([("/", Route::html(page("dev", &hmr)))]),
    );
    // A page on a device of the person's network, listed in allowedHosts, reaching another.
    let device = vec![("device", format!("127.0.0.3:{network}"))];
    serve(
        lan_listener,
        HashMap::from([("/", Route::html(page("lan", &device)))]),
    );
    let machine_saw = serve(machine_listener, HashMap::new());
    let network_saw = serve(network_listener, HashMap::new());
    let data = tempfile::tempdir().expect("a folder");
    let mut config = EngineConfig::new(data.path());
    config.switches = vec![
        format!("--ip-address-space-overrides=127.0.0.2:{lan}=private,127.0.0.3:{network}=private")
            .into(),
    ];
    let Some(browser) = common::browser_of(config).await else {
        return;
    };
    for (url, place, label) in [
        (format!("http://localhost:{dev}/"), "dev", "hmr"),
        (format!("http://127.0.0.2:{lan}/"), "lan", "device"),
    ] {
        ask(&browser, agent(), "browser.open", json!({ "url": url }))
            .await
            .expect("the page opens");
        let said = tried(&browser, &agent(), &[place], &[label]).await;
        assert!(
            said.contains(&format!("{place}:fetch:{label}:ok")),
            "{place}'s fetch went: {said:?}"
        );
    }
    assert_eq!(
        seen(&machine_saw),
        ["/fetch-dev-hmr", "/ws-dev-hmr"],
        "the dev page reached its hot reload"
    );
    assert_eq!(
        seen(&network_saw),
        ["/fetch-lan-device", "/ws-lan-device"],
        "the listed device reached the other"
    );
    browser.service().stop().await.expect("stopped");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn an_agents_document_comes_from_the_network_where_the_persons_service_worker_would_answer() {
    let (site_listener, site) = listen("127.0.0.2").await;
    let document = |from: &str| format!("<!doctype html><title>{from}</title><p>{from}</p>");
    // The person's worker answers `/doc` itself; the network answers otherwise.
    let worker = format!(
        "self.addEventListener('install', () => self.skipWaiting());
         self.addEventListener('activate', (e) => e.waitUntil(self.clients.claim()));
         self.addEventListener('fetch', (e) => {{
           if (new URL(e.request.url).pathname === '/doc')
             e.respondWith(new Response({}, {{ headers: {{ 'Content-Type': 'text/html' }} }}));
         }});",
        js(&document("fromworker"))
    );
    let start = "<!doctype html><p id=\"out\"></p><script>
        navigator.serviceWorker.register('/sw.js');
        navigator.serviceWorker.ready.then(() => document.getElementById('out').textContent = 'ready');
        </script>";
    let site_saw = serve(
        site_listener,
        HashMap::from([
            ("/start", Route::html(start)),
            ("/sw.js", script(worker)),
            ("/doc", Route::html(document("fromnetwork"))),
        ]),
    );
    let data = tempfile::tempdir().expect("a folder");
    let Some(browser) = common::browser(&data).await else {
        return;
    };
    let open = |owner: PageOwner, path: &str| {
        let (browser, url) = (&browser, format!("http://127.0.0.2:{site}{path}"));
        async move {
            ask(browser, owner, "browser.open", json!({ "url": url }))
                .await
                .expect("the page opens")
        }
    };
    let waits = |owner: PageOwner, text: &str| {
        let (browser, text) = (&browser, text.to_owned());
        async move {
            let waited = ask(
                browser,
                owner,
                "browser.wait_for",
                json!({ "text": text, "timeoutMs": 15000 }),
            )
            .await;
            assert!(waited.is_ok(), "{text}: {waited:?}");
        }
    };
    open(PageOwner::Person, "/start").await;
    waits(PageOwner::Person, "ready").await;
    open(PageOwner::Person, "/doc").await;
    waits(PageOwner::Person, "fromworker").await;
    let asked = seen(&site_saw).iter().filter(|p| *p == "/doc").count();
    assert_eq!(asked, 0, "the worker answered the person's /doc");
    open(agent(), "/doc").await;
    waits(agent(), "fromnetwork").await;
    let asked = seen(&site_saw).iter().filter(|p| *p == "/doc").count();
    assert_eq!(asked, 1, "the agent's /doc went to the network");
    browser.service().stop().await.expect("stopped");
}
