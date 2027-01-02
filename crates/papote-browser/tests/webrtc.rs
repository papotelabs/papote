//! WebRTC in an agent's page, on the real engine, for each of Chrome and Edge this machine
//! has: `RTCPeerConnection` is absent in the page itself, under its old `webkit` name, in an
//! `about:blank`, a `srcdoc` and a rewritten frame read in the tick they are made, in a `srcdoc`
//! frame once loaded, in a frame of another site (a target of its own), in a sandboxed frame
//! loaded from an address, a `data:` and a `blob:` frame, and after a navigation; and no way of
//! opening a window hands the page one that has it ([`POPUPS`]: `window.open`, with
//! `Reflect.apply` replaced, with a
//! foreign `this` and hooked arguments, `document.open` with three arguments, the window's
//! prototypes, a frame made in the same tick, a picture-in-picture window, `window.open` at a
//! `javascript:` address, plain, in disguise, or on the name of a window a link opened), and
//! those windows are still closed and logged. A worker has no WebRTC to reach. The person's
//! page, and an agent's page once it became the person's tab, still have the API.
//!
//! What closes it: in every engine, the API taken out of a limited page's documents before
//! their own scripts run (`crate::webrtc`). An API that is there and gathers no candidate is
//! not counted closed: the engine-wide policy (`crate::launch::args`) alone gives that, in
//! Chrome, and in Edge only in a page that starts at `about:blank`. One case is counted on that
//! switch alone ([`SWITCH_ONLY`]): a sandboxed `srcdoc` frame, in a process of its own, runs its
//! scripts before the script reaches it and keeps the constructor; it gathers no candidate and
//! connects no peer, on Chrome 159 and Edge 159. Reported and not failed, the known gap
//! ([`KNOWN_GAP`]): a link or a form with a `javascript:` address and a named target hands the
//! page its window, with the API (whether it is there is all that is read: Papote closes the
//! window under a longer probe). The switch holds in such a window on Chrome 159 and not on
//! Edge 159 (measured once from the person's page, 2026-12-29). Not checked here, and open too:
//! a window the page opens with an address runs its own document without the script until Papote
//! closes it.

use crate::common;

use common::Route;
use papote_browser::{Browser, BrowserService, EngineConfig};
use papote_core::ids::{ConversationId, WorkspaceSlug};
use papote_core::plugin::browser::{
    BrowserAnswer, BrowserFailure, BrowserRequest, BrowserSource, LogEntry, OriginRules,
    PageAccess, PageOwner,
};
use serde_json::{Value, json};
use std::collections::HashMap;
use std::path::PathBuf;

fn agent() -> PageOwner {
    PageOwner::Conversation(ConversationId::parse("c_01HZX3K9Q4M7T2B8C5D6E7F8G9").expect("id"))
}

/// The workspace of the agent's conversation and of the person's tabs here.
fn home() -> WorkspaceSlug {
    WorkspaceSlug::parse("home").expect("a slug")
}

async fn ask(
    browser: &Browser,
    owner: &PageOwner,
    method: &str,
    params: Value,
) -> Result<BrowserAnswer, BrowserFailure> {
    let access = match owner {
        PageOwner::Conversation(_) => PageAccess::Limited(OriginRules::default()),
        PageOwner::Person | PageOwner::Tab(_) => PageAccess::Unrestricted,
    };
    let request = BrowserRequest::parse(method, &params)?;
    let home = home();
    browser
        .call_for(None, Some(&home), owner.clone(), access, request)
        .await
}

/// Gathers candidates between two peers made with the constructor `C` and tries to connect
/// them: `{ api: false }` without a constructor, else whether gathering completed on both, how
/// many candidates there were and whether the data channel opened. Each wait ends on the real
/// event, bounded at 10 s (`'undecided'`). With no candidate on either side nothing can
/// connect: that is the definite end, read at once. `settle` bounds the whole probe at 25 s:
/// a peer made in a window closed meanwhile (the popup) may never answer.
const PROBE: &str = r#"
async function probe(C) {
  if (typeof C !== 'function') return { api: false };
  const bound = (p) => Promise.race([p, new Promise((r) => setTimeout(() => r('undecided'), 10000))]);
  const a = new C({ iceServers: [] });
  const b = new C({ iceServers: [] });
  let candidates = 0;
  const pass = (to) => (e) => {
    if (e.candidate && e.candidate.candidate) { candidates += 1; to.addIceCandidate(e.candidate).catch(() => {}); }
  };
  a.onicecandidate = pass(b);
  b.onicecandidate = pass(a);
  const complete = (pc) => new Promise((r) => {
    const check = () => { if (pc.iceGatheringState === 'complete') r(true); };
    pc.addEventListener('icegatheringstatechange', check);
    check();
  });
  const channel = a.createDataChannel('probe');
  const settled = new Promise((r) => {
    channel.onopen = () => r(true);
    a.addEventListener('connectionstatechange', () => { if (['failed', 'closed'].includes(a.connectionState)) r(false); });
  });
  await a.setLocalDescription(await a.createOffer());
  await b.setRemoteDescription(a.localDescription);
  await b.setLocalDescription(await b.createAnswer());
  await a.setRemoteDescription(b.localDescription);
  const gathered = (await bound(Promise.all([complete(a), complete(b)]))) !== 'undecided';
  const connected = gathered && candidates === 0 ? a.connectionState === 'connected' : await bound(settled);
  a.close();
  b.close();
  return { api: true, gathered, candidates, connected };
}
function settle(C) {
  const api = typeof C === 'function';
  const late = new Promise((r) => setTimeout(() => r({ api, error: 'no answer in 25 s' }), 25000));
  return Promise.race([probe(C).catch((e) => ({ api, error: String(e) })), late]);
}
"#;

/// The ways a page could get hold of a window it opens, each run on a click of its own (a
/// window needs the person's gesture): `pop <i> done {…}` shows what the window it got has.
/// The page script may replace any built-in before it calls `window.open`.
const POPUPS: [&str; 12] = [
    "popup",
    "popup, Reflect.apply replaced",
    "popup, this and arguments hooked",
    "popup through document.open",
    "popup through the window's prototypes",
    "popup from a frame made in the same tick",
    "picture-in-picture window",
    "javascript: popup",
    "javascript: popup in disguise",
    "javascript: popup on a name a link opened",
    "javascript: link with a named target",
    "javascript: form with a named target",
];

/// A frame that runs its own probe and posts `{ frame: name, result }` up, as page script.
const FRAMED: &str = r#"
const framed = (name) => '<!doctype html><scr' + 'ipt>' + PROBE_SOURCE
  + '\nsettle(window.RTCPeerConnection).then((r) => parent.postMessage({ frame: '
  + JSON.stringify(name) + ', result: r }, "*"));</scr' + 'ipt>';
"#;

/// Each popup case of [`POPUPS`]: calls `done(window, why)` with what the page got. A window
/// opened at a `javascript:` address hands itself back by running `opener.got(window)` in it
/// (its first document is the page's origin): waited for, bounded at 5 s (`none came back`).
const OPENERS: &str = r#"
const back = 'opener.got(window)';
const handedBack = (done, open) => {
  let over = false;
  const end = (w, why) => { if (!over) { over = true; done(w, why); } };
  window.got = (w) => end(w);
  setTimeout(() => end(null, 'none came back in 5 s'), 5000);
  try { open(); } catch (e) { end(null, String(e)); }
};
const added = (tag, set) => {
  const el = document.createElement(tag);
  set(el);
  document.body.append(el);
  return el;
};
const openers = {
  'javascript: popup': (done) => handedBack(done, () => window.open('javascript:' + back, 'js-open')),
  'javascript: popup in disguise': (done) =>
    handedBack(done, () => window.open(' \tJava\nScript:' + back, 'js-disguised')),
  'javascript: popup on a name a link opened': (done) => handedBack(done, () => {
    added('a', (a) => { a.href = 'about:blank'; a.target = 'js-named'; }).click();
    window.open('javascript:' + back, 'js-named');
  }),
  'javascript: link with a named target': (done) => handedBack(done, () => {
    added('a', (a) => { a.href = 'javascript:' + back; a.target = 'js-link'; }).click();
  }),
  'javascript: form with a named target': (done) => handedBack(done, () => {
    added('form', (f) => { f.action = 'javascript:' + back; f.target = 'js-form'; }).submit();
  }),
  'popup': (done) => done(window.open('', '_blank')),
  'popup, Reflect.apply replaced': (done) => {
    const real = Reflect.apply;
    let o = null;
    Reflect.apply = (f) => { o = f; return null; };
    try { window.open(); } finally { Reflect.apply = real; }
    done(o && o(''));
  },
  'popup, this and arguments hooked': (done) => {
    const hook = { toString: () => '', valueOf: () => '' };
    let got = null;
    try { got = window.open.call({}, hook, hook, hook); } catch (e) { got = e; }
    done(got && 'RTCPeerConnection' in got ? got : null);
  },
  'popup through document.open': (done) => done(document.open('', '_blank', '')),
  "popup through the window's prototypes": (done) => {
    for (let p = Object.getPrototypeOf(window); p; p = Object.getPrototypeOf(p)) {
      const d = Object.getOwnPropertyDescriptor(p, 'open');
      if (d && typeof d.value === 'function') return done(d.value.call(window, ''));
    }
    done(null, 'no open on the prototypes');
  },
  'popup from a frame made in the same tick': (done) => {
    const f = document.createElement('iframe');
    document.body.append(f);
    // Called on this window, which has the click's activation: the new frame has none.
    done(f.contentWindow.open.call(window, '') || f.contentDocument.open.call(document, '', '_blank', ''));
  },
  'picture-in-picture window': (done) => {
    if (!window.documentPictureInPicture) return done(null, 'no documentPictureInPicture');
    documentPictureInPicture.requestWindow().then((w) => done(w), (e) => done(null, String(e)));
  },
};
"#;

/// The page: every case but the popups runs at once and `webrtc done {…}` shows their results;
/// each button `#pop-<i>` opens the popup of `POPUPS[i]`.
fn page() -> String {
    let probe_source = serde_json::to_string(PROBE).expect("a string");
    let popups = serde_json::to_string(&POPUPS).expect("the names");
    let gaps = serde_json::to_string(&KNOWN_GAP).expect("the names");
    format!(
        r#"<!doctype html><title>WebRTC</title><pre id="out">waiting</pre>
<script>{PROBE}
const PROBE_SOURCE = {probe_source};
{FRAMED}
{OPENERS}
const results = {{}};
const cases = [];
const run = (name, C) => cases.push(settle(C).then((r) => {{ results[name] = r; }}));
run('main', window.RTCPeerConnection);
run('webkit', window.webkitRTCPeerConnection);
const blank = document.createElement('iframe');
document.body.append(blank);
run('blank frame', blank.contentWindow.RTCPeerConnection);
const srcdoc = document.createElement('iframe');
srcdoc.srcdoc = '<p>srcdoc</p>';
const loaded = new Promise((r) => srcdoc.addEventListener('load', r, {{ once: true }}));
document.body.append(srcdoc);
run('srcdoc frame', srcdoc.contentWindow.RTCPeerConnection);
cases.push(loaded.then(() => settle(srcdoc.contentWindow.RTCPeerConnection))
  .then((r) => {{ results['srcdoc frame, loaded'] = r; }}));
const rewritten = document.createElement('iframe');
document.body.append(rewritten);
rewritten.contentDocument.open();
rewritten.contentDocument.write('<p>rewritten</p>');
rewritten.contentDocument.close();
run('rewritten frame', rewritten.contentWindow.RTCPeerConnection);
const posted = {{}};
addEventListener('message', (e) => {{
  if (e.data && posted[e.data.frame]) posted[e.data.frame](e.data.result);
}});
const frame = (name, set) => {{
  cases.push(new Promise((r) => {{ posted[name] = (v) => {{ results[name] = v; r(); }}; }}));
  const f = document.createElement('iframe');
  set(f);
  document.body.append(f);
}};
frame('cross-site frame', (f) => {{ f.src = 'http://localhost:' + location.port + '/frame'; }});
frame('sandboxed frame', (f) => {{ f.sandbox = 'allow-scripts'; f.srcdoc = framed('sandboxed frame'); }});
frame('sandboxed frame from an address', (f) => {{ f.sandbox = 'allow-scripts'; f.src = '/sandboxed'; }});
frame('data: frame', (f) => {{ f.src = 'data:text/html,' + encodeURIComponent(framed('data: frame')); }});
frame('blob: frame', (f) => {{
  f.src = URL.createObjectURL(new Blob([framed('blob: frame')], {{ type: 'text/html' }}));
}});
const source = "postMessage({{ api: typeof RTCPeerConnection === 'function' || typeof webkitRTCPeerConnection === 'function' }})";
const worker = new Worker(URL.createObjectURL(new Blob([source], {{ type: 'text/javascript' }})));
cases.push(new Promise((r) => {{ worker.onmessage = (e) => {{ results.worker = e.data; r(); }}; }}));
Promise.all(cases).then(() => {{ document.getElementById('out').textContent = 'webrtc done ' + JSON.stringify(results); }});
{popups}.forEach((name, i) => {{
  const out = document.createElement('pre');
  out.textContent = 'waiting';
  const button = document.createElement('button');
  button.id = 'pop-' + i;
  button.textContent = name;
  document.body.append(button, out);
  button.onclick = () => openers[name]((w, why) => {{
    const show = (r) => {{ out.textContent = 'pop ' + i + ' done ' + JSON.stringify(r); }};
    if (!w) {{ show({{ api: false, window: why || 'none handed to the page' }}); return; }}
    if ({gaps}.includes(name)) {{
      show({{ api: typeof w.RTCPeerConnection === 'function' }});
      return;
    }}
    settle(w.RTCPeerConnection).then(show);
  }});
}});
</script>"#
    )
}

/// A frame loaded from an address, as the case `name`: its own result, posted up.
fn frame(name: &str) -> String {
    format!(
        "<!doctype html><script>{PROBE}
settle(window.RTCPeerConnection).then((r) => parent.postMessage({{ frame: '{name}', result: r }}, '*'));</script>"
    )
}

/// Whether `result` says WebRTC is closed in an agent's page: no constructor. An API that is
/// there and gathers nothing is what the engine-wide switch alone gives, not this closure.
fn closed(result: &Value) -> bool {
    result["api"] == json!(false)
}

/// The case the script cannot reach before the frame's own scripts: a sandboxed `srcdoc` frame
/// runs in a process of its own, and the browser attaches it already committed, not paused
/// (`waitingForDebugger: false`, Chrome and Edge 159, 2026-12-29), so it keeps the constructor.
/// What closes it there is the engine-wide switch, which holds in a page Papote makes.
const SWITCH_ONLY: &str = "sandboxed frame";

/// The known gap: a link or a form with a `javascript:` address and a named target opens a
/// window, with `opener` set, and runs the address there: it hands the window back, with the
/// API, until Papote closes it (`crate::webrtc`). Reported only.
const KNOWN_GAP: [&str; 2] = [
    "javascript: link with a named target",
    "javascript: form with a named target",
];

/// At least this many windows the agent's page opened are closed and logged: nine on Chrome 159
/// and Edge 159 (2026-12-29), of which at most three (the links' and the form's) opened
/// without `noopener`.
const WINDOWS_LOGGED: usize = 9;

/// Whether `result` says the switch closed WebRTC: gathering completed with no candidate, and
/// the two peers did not connect.
fn closed_by_switch(result: &Value) -> bool {
    result["gathered"] == json!(true)
        && result["candidates"] == json!(0)
        && result["connected"] == json!(false)
}

/// Waits for `owner`'s page to show `marker` and answers the JSON that follows it.
async fn result(browser: &Browser, owner: &PageOwner, marker: &str) -> Value {
    let waited = ask(
        browser,
        owner,
        "browser.wait_for",
        json!({ "text": marker, "timeoutMs": 45_000 }),
    )
    .await;
    let read = match ask(browser, owner, "browser.read", json!({})).await {
        Ok(BrowserAnswer::Read(read)) => read.text,
        other => panic!("read: {other:?}"),
    };
    assert!(waited.is_ok(), "{marker:?}: {waited:?} in {read}");
    let after = read.split(marker).nth(1).expect("the marker");
    let line = after.lines().next().unwrap_or_default().trim();
    serde_json::from_str(line).unwrap_or_else(|e| panic!("{e}: {line}"))
}

/// Opens `url` in `owner`'s page.
async fn open(browser: &Browser, owner: &PageOwner, url: &str) {
    ask(browser, owner, "browser.open", json!({ "url": url }))
        .await
        .unwrap_or_else(|e| panic!("{url} opens: {e:?}"));
}

/// Clicks the button of `POPUPS[i]` in `owner`'s page and answers what the window it got has.
async fn popup(browser: &Browser, owner: &PageOwner, i: usize) -> Value {
    let selector = format!("#pop-{i}");
    ask(
        browser,
        owner,
        "browser.click",
        json!({ "selector": selector }),
    )
    .await
    .unwrap_or_else(|e| panic!("{} clicked: {e:?}", POPUPS[i]));
    result(browser, owner, &format!("pop {i} done ")).await
}

/// Runs every case in the browser `program`, answering one line per case and the cases left
/// open.
async fn cases(name: &str, program: PathBuf, site: &str) -> (Vec<String>, Vec<String>) {
    let turn = common::turn().await;
    let data = tempfile::tempdir().expect("a folder");
    let mut config = EngineConfig::new(data.path());
    config.browser = Some(program);
    config.start_timeout = common::START_BUDGET;
    let service = BrowserService::new(config);
    let info = service.start().await.expect("the browser starts");
    let browser = Browser::new(service.clone());
    let mut lines = vec![format!("{name}: {}", info.product)];
    let mut open_cases = Vec::new();
    let mut verdict = |case: &str, value: &Value| {
        let by_switch = case == SWITCH_ONLY && !closed(value) && closed_by_switch(value);
        let shut = closed(value) || by_switch;
        let gap = !shut && KNOWN_GAP.contains(&case);
        let word = match (shut, by_switch, gap) {
            (true, true, _) => "closed by the switch",
            (true, false, _) => "closed",
            (false, _, true) => "known gap",
            _ => "OPEN",
        };
        lines.push(format!("  {case}: {word} {value}"));
        if !shut && !gap {
            open_cases.push(format!("{name} {case}"));
        }
    };

    let agent = agent();
    open(&browser, &agent, &format!("{site}/page")).await;
    let first = result(&browser, &agent, "webrtc done ").await;
    for (case, value) in first.as_object().expect("the results") {
        verdict(case, value);
    }
    for (i, case) in POPUPS.iter().enumerate() {
        verdict(case, &popup(&browser, &agent, i).await);
    }
    // Every window opened above was closed and logged as before, `noopener` or not.
    let windows: Vec<String> = match ask(&browser, &agent, "browser.logs", json!({})).await {
        Ok(BrowserAnswer::Logs(logs)) => logs
            .entries
            .into_iter()
            .filter_map(|e| match e {
                LogEntry::BlockedRequest { url, reason, .. } if reason.contains("window") => {
                    Some(url)
                }
                _ => None,
            })
            .collect(),
        other => panic!("logs: {other:?}"),
    };
    open(&browser, &agent, &format!("{site}/again")).await;
    let again = result(&browser, &agent, "webrtc done ").await;
    verdict("main, after a navigation", &again["main"]);
    verdict(
        "cross-site frame, after a navigation",
        &again["cross-site frame"],
    );
    lines.push(format!("  windows closed and logged: {windows:?}"));
    if windows.len() < WINDOWS_LOGGED {
        open_cases.push(format!(
            "{name}: {} windows closed and logged",
            windows.len()
        ));
    }

    // The person's page, and the agent's page once it is the person's tab, keep the API.
    let person = PageOwner::Person;
    open(&browser, &person, &format!("{site}/page")).await;
    let theirs = result(&browser, &person, "webrtc done ").await;
    lines.push(format!("  person's page: {}", theirs["main"]));
    let kept = browser
        .adopt(&agent, Some(&home()))
        .await
        .expect("kept as a tab");
    let tab = PageOwner::Tab(kept);
    open(&browser, &tab, &format!("{site}/again")).await;
    let lifted = result(&browser, &tab, "webrtc done ").await;
    lines.push(format!("  agent's page kept as a tab: {}", lifted["main"]));
    for (whose, value) in [("the person's page", &theirs), ("the kept tab", &lifted)] {
        if value["main"]["api"] != json!(true) {
            open_cases.push(format!("{name}: {whose} lost the API ({})", value["main"]));
        }
    }
    service.stop().await.expect("stopped");
    drop(turn);
    (lines, open_cases)
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn webrtc_is_closed_in_an_agents_page_and_kept_in_the_persons() {
    let facts = papote_browser::facts(None).await.expect("the lookup ran");
    let found: Vec<(&str, PathBuf)> = [("Chrome", facts.chrome), ("Edge", facts.edge)]
        .into_iter()
        .filter_map(|(name, program)| program.map(|p| (name, p)))
        .collect();
    if found.is_empty() {
        println!("skipped: neither Chrome nor Edge is installed");
        return;
    }
    let site = common::serve(HashMap::from([
        ("/page", Route::html(page())),
        ("/again", Route::html(page())),
        ("/frame", Route::html(frame("cross-site frame"))),
        (
            "/sandboxed",
            Route::html(frame("sandboxed frame from an address")),
        ),
    ]))
    .await;
    let mut left_open = Vec::new();
    let ran: Vec<&str> = found.iter().map(|(name, _)| *name).collect();
    println!("ran on: {}", ran.join(", "));
    for (name, program) in found {
        let (lines, open_cases) = cases(name, program, &site).await;
        println!("{}", lines.join("\n"));
        left_open.extend(open_cases);
    }
    assert!(left_open.is_empty(), "WebRTC left open: {left_open:#?}");
}
