//! The `papote:plugin/browser` import through the real runner and the plugin host (wiki: Browser
//! plugin, piece 7 and decisions 14 and 16): refused without the `host: browser` grant; with it,
//! a tool call acts on its own conversation's page, the call of a view marked `actsForPerson` on
//! the person's (another view's, or one naming none, on no page), and the plugin can name
//! neither. The input requests (piece 3) pass the same way.

use crate::host_lab;

use async_trait::async_trait;
use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use host_lab::{Lab, built_runner, id, slow_timeouts, ws};
use papote_core::attachment::fixtures::png;
use papote_core::ids::ConversationId;
use papote_core::plugin::browser::{
    BROWSER_API, BrowserAnswer, BrowserFailure, BrowserRequest, BrowserSource, BrowserStatus,
    Clicked, Locator, Opened, PageAccess, PageOwner, PageState, Point, Pressed, Problems,
    Screenshot, ShotOf, Size, Typed, Wheeled,
};
use papote_core::plugin::view_ref::ViewRef;
use papote_core::plugin::{PluginError, PluginHost};
use papote_plugin_host::{BrowserLink, Host, Sandbox};
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};

/// A browser of pages kept by owner: `open` sets the owner's address, `status` tells it; each
/// input request is recorded with its owner and answered as done.
#[derive(Default)]
struct Pages(
    Mutex<BTreeMap<PageOwner, String>>,
    Mutex<Vec<(PageOwner, BrowserRequest)>>,
);

#[async_trait]
impl BrowserSource for Pages {
    async fn call(
        &self,
        owner: PageOwner,
        _access: PageAccess,
        request: BrowserRequest,
    ) -> Result<BrowserAnswer, BrowserFailure> {
        let size = Size {
            width: 1280,
            height: 800,
        };
        let mut pages = self.0.lock().unwrap();
        match request {
            BrowserRequest::Status => Ok(BrowserAnswer::Status(BrowserStatus {
                api: BROWSER_API,
                engine: None,
                page: pages.get(&owner).map(|url| PageState {
                    url: url.clone(),
                    title: String::new(),
                    size,
                }),
            })),
            BrowserRequest::Open(open) => {
                pages.insert(owner, open.url.clone());
                Ok(BrowserAnswer::Opened(Opened {
                    url: open.url,
                    status: Some(200),
                    title: String::new(),
                    size,
                    problems: Problems::default(),
                    notice: None,
                }))
            }
            BrowserRequest::Screenshot(_) => {
                self.1.lock().unwrap().push((owner, request.clone()));
                Ok(BrowserAnswer::Screenshot(page_shot()))
            }
            BrowserRequest::Click(_)
            | BrowserRequest::Type(_)
            | BrowserRequest::Press(_)
            | BrowserRequest::Wheel(_) => {
                self.1.lock().unwrap().push((owner, request.clone()));
                Ok(done(&request))
            }
            _ => Err(BrowserFailure::Failed("not in this test".into())),
        }
    }
}

/// Where the fake browser says it saved its screenshot.
const SAVED: &str = "C:/papote-data/browser/screenshots/c_01HZX3K9Q4M7T2B8C5D6E7F8GA/shot-1.png";

/// A screenshot as the engine answers it: a 1280×800 PNG, base64, and its saved path.
fn page_shot() -> Screenshot {
    let bytes = png(1280, 800);
    Screenshot {
        url: "http://localhost:1430/".into(),
        title: "Papote".into(),
        of: ShotOf::Viewport,
        element: None,
        mime_type: "image/png".into(),
        data: STANDARD.encode(&bytes),
        width: 1280,
        height: 800,
        bytes: bytes.len() as u32,
        scale: 1.0,
        cut: false,
        path: SAVED.into(),
        saved_to: None,
        highlighted: Vec::new(),
    }
}

/// The answer of an input request, as the engine would give it.
fn done(request: &BrowserRequest) -> BrowserAnswer {
    let at = Point { x: 10.0, y: 20.0 };
    let (url, problems) = (String::from("http://localhost:1430/"), Problems::default());
    match request {
        BrowserRequest::Click(_) => BrowserAnswer::Clicked(Clicked {
            clicked: "button#go".into(),
            at,
            navigated: false,
            url,
            title: String::new(),
            problems,
        }),
        BrowserRequest::Type(typed) => BrowserAnswer::Typed(Typed {
            typed: "input#name".into(),
            length: typed.text.chars().count() as u32,
            cleared: typed.clear(),
            submitted: typed.submit,
            problems,
        }),
        BrowserRequest::Press(press) => BrowserAnswer::Pressed(Pressed {
            key: press.key.clone(),
            code: String::new(),
            to: "the page (body)".into(),
            held_ms: press.hold_ms(),
            url,
            problems,
        }),
        _ => BrowserAnswer::Wheeled(Wheeled {
            at,
            over: "div#list".into(),
            scrolled: Vec::new(),
            url,
            problems,
        }),
    }
}

/// A host whose plugin asks for `host`, granted as asked, over `pages`. It has two tabs: the
/// `browser` tab acts for the person when `host` asks for `browser.person` or `terminal.person`
/// (one of which the reader requires of it), the `notes` tab does not.
fn host_asking(host: Value, pages: Arc<Pages>) -> (Lab, Host) {
    let acts = host.as_array().is_some_and(|h| {
        h.iter()
            .any(|c| c == "browser.person" || c == "terminal.person")
    });
    let tabs = json!({ "shell.tab": [
        { "id": "browser", "title": "Browser", "view": "dist/tab.js", "actsForPerson": acts },
        { "id": "notes", "title": "Notes", "view": "dist/notes.js" }
    ] });
    let lab = Lab::with_contributions(json!({ "host": host }), tabs);
    let sandbox = Sandbox {
        runner: built_runner(),
        app_data: lab.app_data(),
        home: None,
        proxy: None,
        secrets: Default::default(),
        claude: Default::default(),
        providers: Default::default(),
        browser: BrowserLink::new(pages),
        terminal: Default::default(),
        run: Default::default(),
    };
    let (host, _) = lab.host_in(sandbox, slow_timeouts(), |_| {});
    (lab, host)
}

fn conversation(id: &str) -> ConversationId {
    ConversationId::parse(id).unwrap()
}

/// The plugin's `browser` tool, called by a turn of `conversation`.
async fn tool(host: &Host, conversation: &ConversationId, method: &str, params: Value) -> Value {
    let args = json!({ "method": method, "params": params });
    let outcome = host
        .call_tool_for(conversation, None, &ws(), &id(), "browser", &args)
        .await
        .unwrap();
    if outcome.is_error {
        return json!({ "error": outcome.content });
    }
    serde_json::from_str(&outcome.content).unwrap()
}

/// The plugin's `browser` handler, called by its Browser tab, the view acting for the person.
async fn view(host: &Host, method: &str, params: Value) -> Value {
    view_named(host, Some("shell.tab:browser"), method, params)
        .await
        .unwrap()
}

/// The plugin's `browser` handler, called by the view the shell names `view` (none: unnamed).
async fn view_named(
    host: &Host,
    view: Option<&str>,
    method: &str,
    params: Value,
) -> Result<Value, PluginError> {
    let view = view.map(|v| ViewRef::parse(v).unwrap());
    let args = json!({ "method": method, "params": params });
    host.call_view(&ws(), id().as_str(), view.as_ref(), "browser", args)
        .await
}

#[tokio::test]
async fn a_plugin_without_the_grant_is_refused() {
    let pages = Arc::new(Pages::default());
    let (_lab, host) = host_asking(json!(["clipboard.write"]), pages.clone());
    let a = conversation("c_01HZX3K9Q4M7T2B8C5D6E7F8GA");
    let answer = tool(&host, &a, "browser.status", json!({})).await;
    let error = answer["error"].as_str().unwrap_or_default();
    assert!(error.contains("not granted the browser"), "{answer}");
    let answer = view(&host, "browser.status", json!({})).await;
    assert!(answer["error"].as_str().is_some(), "{answer}");
    assert!(pages.0.lock().unwrap().is_empty());
}

#[tokio::test]
async fn a_granted_plugin_reaches_only_its_callers_page() {
    let pages = Arc::new(Pages::default());
    let (_lab, host) = host_asking(json!(["browser", "browser.person"]), pages.clone());
    let a = conversation("c_01HZX3K9Q4M7T2B8C5D6E7F8GA");
    let b = conversation("c_01HZX3K9Q4M7T2B8C5D6E7F8GB");

    let status = tool(&host, &a, "browser.status", json!({})).await;
    assert_eq!(status, json!({ "api": 1, "engine": null, "page": null }));

    // A tool call of A opens A's page.
    let url = "http://localhost:1430/";
    let opened = tool(&host, &a, "browser.open", json!({ "url": url })).await;
    assert_eq!(opened["url"], url, "{opened}");
    let mine = tool(&host, &a, "browser.status", json!({})).await;
    assert_eq!(mine["page"]["url"], url);
    // B's call and the person's view see their own pages, which have none.
    assert_eq!(
        tool(&host, &b, "browser.status", json!({})).await["page"],
        Value::Null
    );
    assert_eq!(
        view(&host, "browser.status", json!({})).await["page"],
        Value::Null
    );

    // A cannot address B's page nor the person's.
    for owner in [json!({ "conversation": b.to_string() }), json!("person")] {
        let params = json!({ "url": "http://localhost:9/", "owner": owner });
        let answer = tool(&host, &a, "browser.open", params).await;
        let error = answer["error"].as_str().unwrap_or_default();
        assert!(error.contains("not a plugin's to name"), "{answer}");
    }
    let opened: Vec<PageOwner> = pages.0.lock().unwrap().keys().cloned().collect();
    assert_eq!(opened, [PageOwner::Conversation(a)]);
}

#[tokio::test]
async fn input_requests_act_on_the_callers_page() {
    let pages = Arc::new(Pages::default());
    let (_lab, host) = host_asking(json!(["browser", "browser.person"]), pages.clone());
    let a = conversation("c_01HZX3K9Q4M7T2B8C5D6E7F8GA");

    let clicked = tool(
        &host,
        &a,
        "browser.click",
        json!({ "text": "Send", "v": 1 }),
    )
    .await;
    assert_eq!(clicked["clicked"], "button#go", "{clicked}");
    let typed = json!({ "label": "Name", "text": "Ada", "clear": false });
    let typed = tool(&host, &a, "browser.type", typed).await;
    assert_eq!(
        (typed["length"].as_u64(), typed["cleared"].as_bool()),
        (Some(3), Some(false))
    );
    let wheel = json!({ "x": 5, "y": 5, "deltaY": 100 });
    assert_eq!(
        tool(&host, &a, "browser.wheel", wheel).await["over"],
        "div#list"
    );
    // The person's view presses on the person's page.
    let held = json!({ "key": "a", "holdMs": 300, "selector": "body" });
    assert_eq!(view(&host, "browser.press", held).await["heldMs"], 300);

    // Neither names a page, and bad params never reach the browser.
    let named = json!({ "text": "Send", "owner": "person" });
    let answer = tool(&host, &a, "browser.click", named).await;
    let error = answer["error"].as_str().unwrap_or_default();
    assert!(error.contains("not a plugin's to name"), "{answer}");
    let answer = tool(&host, &a, "browser.wheel", json!({ "x": 5, "y": 5 })).await;
    let error = answer["error"].as_str().unwrap_or_default();
    assert!(error.contains("not 0"), "{answer}");

    let done = pages.1.lock().unwrap();
    let seen: Vec<(PageOwner, &str)> = done
        .iter()
        .map(|(owner, request)| (owner.clone(), request.method()))
        .collect();
    let mine = PageOwner::Conversation(a);
    assert_eq!(
        seen,
        [
            (mine.clone(), "browser.click"),
            (mine.clone(), "browser.type"),
            (mine, "browser.wheel"),
            (PageOwner::Person, "browser.press"),
        ]
    );
    let BrowserRequest::Click(click) = &done[0].1 else {
        panic!("a click")
    };
    assert_eq!(click.locator(), Some(Locator::Text("Send".into())));
}

#[tokio::test]
async fn only_the_view_acting_for_the_person_reaches_its_page() {
    let pages = Arc::new(Pages::default());
    let (_lab, host) = host_asking(json!(["browser", "browser.person"]), pages.clone());
    let url = "http://localhost:1430/";

    // The Browser tab opens the person's page.
    let opened = view(&host, "browser.open", json!({ "url": url })).await;
    assert_eq!(opened["url"], url, "{opened}");

    // The Notes tab, of the same plugin, and a call naming no view are refused.
    for (named, why) in [
        (
            Some("shell.tab:notes"),
            "shell.tab:notes does not act for the person",
        ),
        (None, "names no view"),
    ] {
        let answer = view_named(&host, named, "browser.status", json!({}))
            .await
            .unwrap();
        let error = answer["error"].as_str().unwrap_or_default();
        assert!(error.contains(why), "{named:?}: {answer}");
    }

    // A view the manifest does not declare is refused before the plugin is asked.
    let forged = view_named(&host, Some("shell.tab:forged"), "browser.status", json!({})).await;
    match forged {
        Err(PluginError::Invalid(why)) => {
            assert!(why.contains("declares no view shell.tab:forged"), "{why}")
        }
        other => panic!("not refused: {other:?}"),
    }
    let opened: Vec<PageOwner> = pages.0.lock().unwrap().keys().cloned().collect();
    assert_eq!(opened, [PageOwner::Person]);
}

#[tokio::test]
async fn a_screenshot_reaches_the_engine_as_an_image_with_its_path() {
    let pages = Arc::new(Pages::default());
    let (_lab, host) = host_asking(json!(["browser"]), pages.clone());
    let a = conversation("c_01HZX3K9Q4M7T2B8C5D6E7F8GA");

    // The plugin's tool relays the core's answer as the Browser plugin's `screenshot` does.
    let args = json!({ "params": { "fullPage": false } });
    let outcome = host
        .call_tool_for(&a, None, &ws(), &id(), "browser_shot", &args)
        .await
        .unwrap();
    assert!(!outcome.is_error, "{}", outcome.content);
    assert!(outcome.content.contains(SAVED), "{}", outcome.content);
    // The engine gets the image's bytes, not text, and where it was saved.
    assert_eq!(outcome.images.len(), 1);
    assert_eq!(outcome.images[0].bytes, png(1280, 800));
    assert_eq!(outcome.images[0].path.as_deref(), Some(SAVED));

    let done = pages.1.lock().unwrap();
    assert_eq!(done.len(), 1);
    assert_eq!(done[0].0, PageOwner::Conversation(a));
    assert_eq!(done[0].1.method(), "browser.screenshot");
}

#[tokio::test]
async fn without_browser_person_no_view_reaches_the_persons_page() {
    let pages = Arc::new(Pages::default());
    let (_lab, host) = host_asking(json!(["browser"]), pages.clone());
    let a = conversation("c_01HZX3K9Q4M7T2B8C5D6E7F8GA");
    // The agents' pages work as before.
    let status = tool(&host, &a, "browser.status", json!({})).await;
    assert!(status.get("error").is_none(), "{status}");
    // The Browser tab cannot act for the person: its call reaches no page.
    let answer = view(&host, "browser.open", json!({ "url": "file:///C:/" })).await;
    assert!(answer["error"].as_str().is_some(), "{answer}");
    let opened: Vec<PageOwner> = pages.0.lock().unwrap().keys().cloned().collect();
    assert!(!opened.contains(&PageOwner::Person), "{opened:?}");
}

#[tokio::test]
async fn terminal_person_does_not_drive_the_browser_as_the_person() {
    let pages = Arc::new(Pages::default());
    let grant = json!(["browser", "terminal", "terminal.person"]);
    let (_lab, host) = host_asking(grant, pages.clone());
    // The tab is `actsForPerson`, allowed by `terminal.person`, but the browser asks its own.
    let answer = view(&host, "browser.open", json!({ "url": "file:///C:/" })).await;
    let error = answer["error"].as_str().unwrap_or_default();
    assert!(error.contains("browser.person"), "{answer}");
    let opened: Vec<PageOwner> = pages.0.lock().unwrap().keys().cloned().collect();
    assert!(!opened.contains(&PageOwner::Person), "{opened:?}");
}
