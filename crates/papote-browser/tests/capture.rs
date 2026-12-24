//! Screenshots and audits on the real engine (build piece 6), against pages this test serves on
//! 127.0.0.1, from an agent's page (guarded by the origin rules): the window, an element below
//! the fold and the whole page, each saved in the data folder and looked at pixel by pixel; a
//! page of noise falling back to JPEG under the size limit; the answer relayed as a plugin
//! would, read back by the core as an image with its path; and axe-core run on a page whose
//! Content-Security-Policy forbids every script, and unseen by the page's own scripts.

use crate::common;

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use common::{Route, browser};
use papote_browser::Browser;
use papote_core::attachment::{ImageLimits, check_image};
use papote_core::ids::ConversationId;
use papote_core::plugin::browser::{
    Audit, BrowserAnswer, BrowserFailure, BrowserRequest, BrowserSource, OriginRules, PageAccess,
    PageOwner, SCREENSHOT_MAX_BYTES, SCREENSHOT_MAX_SIDE, Screenshot, ShotOf, UNTRUSTED_OPEN,
};
use papote_core::plugin::mcp::{MAX_LINE, tool_outcome};
use serde_json::{Value, json};
use std::collections::HashMap;

const CONV: &str = "c_01HZX3K9Q4M7T2B8C5D6E7F8G9";

/// Red band at the top, a green box far below the fold, 20 000 px tall; an image with no alt
/// text and a button with no name for axe. No script may run on it.
const PAGE: &str = r#"<!doctype html>
<html><head><meta charset="utf-8"><title>Shots</title>
<style>
html, body { margin: 0; background: #ffffff }
#band { height: 100px; background: #ff0000 }
#target { position: absolute; left: 300px; top: 3000px; width: 200px; height: 100px; background: #00ff00 }
#tall { height: 20000px }
</style></head>
<body><div id="band"></div><div id="target"></div>
<img src="data:image/gif;base64,R0lGODlhAQABAAAAACw=" width="10" height="10">
<button></button>
<div id="tall"></div></body></html>"#;

/// A page of 1500 px, short enough for a whole-page shot at scale 1, with a box far down.
const SMALL: &str = r#"<!doctype html>
<html><head><meta charset="utf-8"><title>Small</title>
<style>
html, body { margin: 0; background: #ffffff }
#box { position: absolute; left: 100px; top: 1200px; width: 100px; height: 50px; background: #00ff00 }
#tall { height: 1500px }
</style></head>
<body><div id="box"></div><div id="tall"></div></body></html>"#;

/// The outline's red, #e11d48.
const OUTLINE: [u8; 3] = [225, 29, 72];

/// Noise over the whole window, which no PNG compresses; its title says whether axe is seen in
/// the page's own world.
const NOISE: &str = r#"<!doctype html>
<html><head><meta charset="utf-8"><title>noise</title>
<style>html, body { margin: 0 } canvas { display: block }</style></head>
<body><canvas id="c"></canvas><script>
const c = document.getElementById('c');
c.width = innerWidth; c.height = innerHeight;
const g = c.getContext('2d');
const img = g.createImageData(c.width, c.height);
for (let i = 0; i < img.data.length; i++) img.data[i] = (Math.random() * 256) | 0;
g.putImageData(img, 0, 0);
setInterval(() => { document.title = 'axe seen: ' + (typeof window.axe); }, 50);
</script></body></html>"#;

async fn serve() -> String {
    let csp = "Content-Type: text/html\r\nContent-Security-Policy: default-src 'none'; \
               style-src 'unsafe-inline'; img-src data:\r\n";
    common::serve(HashMap::from([
        (
            "/shots",
            Route {
                status: "200 OK",
                headers: csp.into(),
                body: PAGE.into(),
            },
        ),
        ("/noise", Route::html(NOISE)),
        ("/small", Route::html(SMALL)),
    ]))
    .await
}

fn agent() -> PageOwner {
    PageOwner::Conversation(ConversationId::parse(CONV).unwrap())
}

async fn ask(
    browser: &Browser,
    method: &str,
    params: Value,
) -> Result<BrowserAnswer, BrowserFailure> {
    let request = BrowserRequest::parse(method, &params)?;
    let access = PageAccess::Limited(OriginRules::default());
    browser.call(agent(), access, request).await
}

async fn shot(browser: &Browser, params: Value) -> Screenshot {
    match ask(browser, "browser.screenshot", params).await {
        Ok(BrowserAnswer::Screenshot(shot)) => shot,
        other => panic!("a screenshot: {other:?}"),
    }
}

async fn audit(browser: &Browser, params: Value) -> Result<Audit, BrowserFailure> {
    match ask(browser, "browser.audit", params).await? {
        BrowserAnswer::Audit(audit) => Ok(audit),
        other => panic!("an audit: {other:?}"),
    }
}

/// The PNG's pixels: width, height and RGBA rows.
fn pixels(bytes: &[u8]) -> (u32, u32, Vec<u8>) {
    let mut decoder = png::Decoder::new(std::io::Cursor::new(bytes));
    decoder.set_transformations(png::Transformations::EXPAND | png::Transformations::ALPHA);
    let mut reader = decoder.read_info().unwrap();
    let mut buffer = vec![0; reader.output_buffer_size().unwrap()];
    let info = reader.next_frame(&mut buffer).unwrap();
    buffer.truncate(info.buffer_size());
    (info.width, info.height, buffer)
}

/// The colour at (x, y), without alpha.
fn at(image: &(u32, u32, Vec<u8>), x: u32, y: u32) -> [u8; 3] {
    let i = ((y * image.0 + x) * 4) as usize;
    [image.2[i], image.2[i + 1], image.2[i + 2]]
}

/// Checks what every screenshot holds: the saved file is the image, in the conversation's own
/// folder of the data folder, and within the limits.
fn check_saved(shot: &Screenshot, data: &std::path::Path) -> Vec<u8> {
    let bytes = STANDARD.decode(&shot.data).unwrap();
    assert_eq!(
        std::fs::read(&shot.path).unwrap(),
        bytes,
        "the file is the image"
    );
    let folder = data.join("browser").join("screenshots").join(CONV);
    assert_eq!(
        std::path::Path::new(&shot.path).parent(),
        Some(folder.as_path())
    );
    assert_eq!(shot.bytes as usize, bytes.len());
    assert!(bytes.len() <= SCREENSHOT_MAX_BYTES);
    assert!(shot.width.max(shot.height) <= SCREENSHOT_MAX_SIDE);
    let facts = check_image(&bytes, &ImageLimits::default()).unwrap();
    assert_eq!((facts.width, facts.height), (shot.width, shot.height));
    assert_eq!(facts.mime.as_str(), shot.mime_type);
    bytes
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn screenshots_of_the_window_an_element_and_the_page() {
    let data = tempfile::tempdir().unwrap();
    let Some(browser) = browser(&data).await else {
        return;
    };
    let site = serve().await;
    let none = ask(&browser, "browser.screenshot", json!({})).await;
    assert!(matches!(none, Err(BrowserFailure::Failed(m)) if m.contains("open")));
    ask(
        &browser,
        "browser.open",
        json!({ "url": format!("{site}/shots") }),
    )
    .await
    .unwrap();

    // The window: 1280×800, unscaled, the red band on top.
    let window = shot(&browser, json!({})).await;
    assert_eq!(window.of, ShotOf::Viewport);
    assert_eq!(
        (window.width, window.height, window.scale),
        (1280, 800, 1.0)
    );
    assert_eq!(
        (window.mime_type.as_str(), window.cut),
        ("image/png", false)
    );
    assert_eq!(window.title, "Shots");
    let image = pixels(&check_saved(&window, data.path()));
    assert_eq!(at(&image, 5, 5), [255, 0, 0]);
    assert_eq!(at(&image, 5, 300), [255, 255, 255]);

    // An element far below the fold: green, edge to edge.
    let element = shot(&browser, json!({ "selector": "#target" })).await;
    assert_eq!(element.of, ShotOf::Element);
    assert_eq!(element.element.as_deref(), Some("div#target"));
    assert_eq!((element.width, element.height), (200, 100));
    let image = pixels(&check_saved(&element, data.path()));
    for (x, y) in [(1, 1), (100, 50), (198, 98)] {
        assert_eq!(at(&image, x, y), [0, 255, 0], "at {x},{y}");
    }

    // The element was scrolled to the middle: the window now shows it there.
    let image = pixels(&check_saved(&shot(&browser, json!({})).await, data.path()));
    assert_eq!(at(&image, 400, 400), [0, 255, 0]);
    assert_eq!(at(&image, 5, 5), [255, 255, 255]);

    // The whole page: cut at 8000 CSS px, scaled so 8000 becomes 1568.
    let page = shot(&browser, json!({ "fullPage": true })).await;
    assert_eq!(page.of, ShotOf::FullPage);
    assert!(page.cut);
    assert_eq!(page.height, SCREENSHOT_MAX_SIDE);
    assert!((250..=252).contains(&page.width), "{}", page.width);
    let image = pixels(&check_saved(&page, data.path()));
    assert_eq!(at(&image, 2, 2), [255, 0, 0]);
    // The green box at 3000 CSS px is at 588 image px.
    assert_eq!(at(&image, 78, 598), [0, 255, 0]);

    let missing = ask(
        &browser,
        "browser.screenshot",
        json!({ "selector": "#nope" }),
    )
    .await;
    assert!(matches!(missing, Err(BrowserFailure::Failed(m)) if m.contains("no element")));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn highlighted_elements_are_outlined_where_they_are_and_only_in_that_shot() {
    let data = tempfile::tempdir().unwrap();
    let Some(browser) = browser(&data).await else {
        return;
    };
    let site = serve().await;
    ask(
        &browser,
        "browser.open",
        json!({ "url": format!("{site}/shots") }),
    )
    .await
    .unwrap();
    // Scrolls #target to the middle of the window: its box is at (300, 350), 200×100.
    shot(&browser, json!({ "selector": "#target" })).await;

    let marked = shot(
        &browser,
        json!({ "highlight": [{ "selector": "#target", "label": "wide" }, { "selector": "nav" },
                              { "selector": "[[" }] }),
    )
    .await;
    let found: Vec<(&str, u32)> = marked
        .highlighted
        .iter()
        .map(|h| (h.selector.as_str(), h.matched))
        .collect();
    assert_eq!(found, [("#target", 1), ("nav", 0), ("[[", 0)]);
    let image = pixels(&check_saved(&marked, data.path()));
    // The outline is 3 px wide, 2 px off the box: x 295..298 on the left, the box stays green.
    assert_eq!(at(&image, 296, 400), OUTLINE);
    assert_eq!(at(&image, 400, 400), [0, 255, 0]);
    // The badge sits just above the top-left corner of the outline.
    assert_eq!(at(&image, 296, 332), OUTLINE);

    // Nothing is left behind, and the page's own element was not touched.
    let plain = pixels(&check_saved(&shot(&browser, json!({})).await, data.path()));
    assert_eq!(at(&plain, 296, 400), [255, 255, 255]);
    assert_eq!(at(&plain, 296, 332), [255, 255, 255]);

    // The whole page: the outline is at the document position of the box, far below the fold.
    ask(
        &browser,
        "browser.open",
        json!({ "url": format!("{site}/small") }),
    )
    .await
    .unwrap();
    let page = shot(
        &browser,
        json!({ "fullPage": true, "highlight": [{ "selector": "#box" }] }),
    )
    .await;
    assert_eq!(page.scale, 1.0);
    let image = pixels(&check_saved(&page, data.path()));
    assert_eq!(at(&image, 96, 1225), OUTLINE);
    assert_eq!(at(&image, 150, 1225), [0, 255, 0]);
    let plain = pixels(&check_saved(
        &shot(&browser, json!({ "fullPage": true })).await,
        data.path(),
    ));
    assert_eq!(at(&plain, 96, 1225), [255, 255, 255]);

    // More than ten entries are refused before anything is drawn.
    let too_many: Vec<Value> = (0..11).map(|_| json!({ "selector": "a" })).collect();
    let refused = ask(
        &browser,
        "browser.screenshot",
        json!({ "highlight": too_many }),
    )
    .await;
    assert!(matches!(refused, Err(BrowserFailure::Invalid(_))));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_screenshot_too_big_for_a_png_is_a_jpeg_and_relays_as_an_image() {
    let data = tempfile::tempdir().unwrap();
    let Some(browser) = browser(&data).await else {
        return;
    };
    let site = serve().await;
    let open = json!({ "url": format!("{site}/noise"), "width": 3840, "height": 2160 });
    ask(&browser, "browser.open", open).await.unwrap();

    // 3840×2160 of noise, scaled to 1568 wide: as a PNG it would be about 4 MB.
    let noise = shot(&browser, json!({})).await;
    assert_eq!((noise.width, noise.height), (1568, 882));
    assert_eq!(noise.mime_type, "image/jpeg");
    let bytes = check_saved(&noise, data.path());
    assert!(noise.path.ends_with(".jpg"), "{}", noise.path);
    println!("noise: {} bytes as JPEG", bytes.len());

    // Relayed as the plugin's tool returns it (piece 8): the core reads one image, its bytes
    // and saved path, and the plugin's line fits.
    let result = json!({ "content": [
        { "type": "text", "text": format!("Screenshot of {}", noise.url) },
        { "type": "image", "data": noise.data, "mimeType": noise.mime_type,
          "_meta": { "papote/path": noise.path } },
    ] });
    let line = json!({ "jsonrpc": "2.0", "id": 7, "result": result }).to_string();
    assert!(line.len() < MAX_LINE, "{} bytes", line.len());
    let (outcome, _) = tool_outcome(&result);
    assert_eq!(outcome.images.len(), 1);
    assert_eq!(outcome.images[0].bytes, bytes);
    assert_eq!(outcome.images[0].path.as_deref(), Some(noise.path.as_str()));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn axe_runs_on_a_page_that_forbids_scripts() {
    let data = tempfile::tempdir().unwrap();
    let Some(browser) = browser(&data).await else {
        return;
    };
    let site = serve().await;
    ask(
        &browser,
        "browser.open",
        json!({ "url": format!("{site}/shots") }),
    )
    .await
    .unwrap();

    let found = audit(&browser, json!({})).await.unwrap();
    assert_eq!(found.axe, "4.14.1");
    assert_eq!(found.title, "Shots");
    let ids: Vec<&str> = found.violations.iter().map(|v| v.id.as_str()).collect();
    assert!(ids.contains(&"image-alt"), "{ids:?}");
    assert!(ids.contains(&"button-name"), "{ids:?}");
    assert_eq!(found.violations[0].impact.as_deref(), Some("critical"));
    assert!(found.passes > 0);
    let image = found
        .violations
        .iter()
        .find(|v| v.id == "image-alt")
        .unwrap();
    assert_eq!(image.nodes, 1);
    assert_eq!(image.examples[0].target, "img");
    // From an agent's page, axe's summary may quote the page: it comes marked.
    assert!(image.examples[0].summary.starts_with(UNTRUSTED_OPEN));

    // Only some rules, only some of the page.
    let tagged = audit(
        &browser,
        json!({ "selector": "button", "tags": ["wcag2a"] }),
    )
    .await
    .unwrap();
    let ids: Vec<&str> = tagged.violations.iter().map(|v| v.id.as_str()).collect();
    assert_eq!(ids, ["button-name"]);
    let missing = audit(&browser, json!({ "selector": "nav" })).await;
    assert!(matches!(missing, Err(BrowserFailure::Failed(m)) if m.contains("no element")));
    let invalid = audit(&browser, json!({ "selector": "[[" })).await;
    assert!(matches!(invalid, Err(BrowserFailure::Failed(m)) if m.contains("not a valid")));

    // The page's own scripts never see axe: it ran in a world of its own.
    ask(
        &browser,
        "browser.open",
        json!({ "url": format!("{site}/noise") }),
    )
    .await
    .unwrap();
    audit(&browser, json!({})).await.unwrap();
    let waited = ask(
        &browser,
        "browser.wait_for",
        json!({ "text": "never there", "timeoutMs": 200 }),
    )
    .await;
    assert!(waited.is_err());
    let Ok(BrowserAnswer::Status(status)) = ask(&browser, "browser.status", json!({})).await else {
        panic!("a status")
    };
    assert_eq!(status.page.unwrap().title, "axe seen: undefined");
}
