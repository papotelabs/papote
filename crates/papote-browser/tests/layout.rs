//! `browser.layout` on the real engine: the in-page script run against small pages that each hold
//! known defects, and against one that holds none, from an agent's page (so its summaries come
//! marked untrusted). The page's own scripts cannot bend the result.

use crate::common;

use common::{Route, browser};
use papote_browser::Browser;
use papote_core::ids::ConversationId;
use papote_core::plugin::browser::{
    BrowserAnswer, BrowserFailure, BrowserRequest, BrowserSource, Layout, LayoutDefect,
    OriginRules, PageAccess, PageOwner, UNTRUSTED_OPEN,
};
use serde_json::{Value, json};
use std::collections::HashMap;

const CONV: &str = "c_01HZX3K9Q4M7T2B8C5D6E7F8GB";

/// One defect of each kind, each on an element of its own id. The page is 1500px wide.
const DEFECTS: &str = r##"<!doctype html>
<html><head><meta charset="utf-8"><title>Layout lab</title>
<style>
body { margin: 0; font: 16px/20px Arial, sans-serif }
p, .i { margin: 0 }
#clip { width: 80px; overflow: hidden; white-space: nowrap }
#ell { width: 80px; overflow: hidden; white-space: nowrap; text-overflow: ellipsis }
#clip2 { width: 200px; height: 20px; overflow: hidden }
#spill { width: 100px; height: 40px; background: #eee }
#spill .wide { width: 220px; height: 20px; background: #ccf }
#o2 { position: relative; top: -14px }
#cov { display: block; width: 120px; height: 30px; padding: 0 }
#cover { position: relative; height: 30px; margin-top: -30px; background: #f88 }
#off { position: absolute; left: -30px; top: 600px; width: 100px; height: 30px; display: block }
#wide { width: 1500px; height: 10px; background: #ccc }
#mis { display: flex }
#mis div { width: 80px; height: 20px; background: #eee }
#m2 { margin-top: 2px }
#col .i:nth-child(3) { margin-left: 2px }
#sprite { position: absolute; width: 0; height: 0 }
#void { width: 0; height: 0; padding: 0; border: 0 }
</style></head><body>
<div id="clip">This text is far too long for its box</div>
<div id="ell">This text is far too long for its box</div>
<div id="clip2"><div>Seen line</div><div>Hidden line below</div></div>
<div id="spill"><div class="wide"></div></div>
<p id="o1">First paragraph</p><p id="o2">Second paragraph</p>
<button id="cov">Pay</button><div id="cover"></div>
<a id="off" href="#">Off left</a>
<div id="wide"></div>
<div id="mis"><div id="m1">One</div><div id="m2">Two</div></div>
<div id="col"><div class="i">a</div><div class="i">b</div><div class="i">c</div></div>
<img id="gone" src="/missing.png" width="40" height="40" alt="gone">
<svg id="sprite"><symbol id="ok" viewBox="0 0 10 10"><path d="M0 0h10v10z"/></symbol></svg>
<svg id="fine" width="16" height="16"><use href="#ok"/></svg>
<svg id="nosym" width="16" height="16"><use href="#nope"/></svg>
<svg id="flat" width="0" height="0"><rect width="10" height="10"/></svg>
<button id="void"></button>
<script>
// A page that lies about its boxes: the check runs in a world of its own, out of reach.
Element.prototype.getBoundingClientRect = () => ({ left: 0, top: 0, right: 0, bottom: 0, width: 0, height: 0 });
</script>
</body></html>"##;

/// Everything the check must let be: hidden things, overlays, scroll containers, aligned rows.
const CLEAN: &str = r##"<!doctype html>
<html><head><meta charset="utf-8"><title>Clean</title>
<style>
body { margin: 0; font: 16px/20px Arial, sans-serif }
h1, p, ul, .row { margin: 0 }
.row { display: flex; align-items: center; gap: 8px }
.row button { height: 30px; padding: 0 8px }
.scroll { width: 120px; height: 40px; overflow: auto; white-space: nowrap }
.tip { position: absolute; left: 200px; top: 4px; z-index: 5; background: #ffd }
.sr { position: absolute; width: 1px; height: 1px; overflow: hidden; clip: rect(0 0 0 0) }
.parked { position: absolute; left: -9999px; top: 0 }
.card { overflow: hidden; width: 200px; height: 20px }
.stack { display: flex; flex-direction: column }
.float { float: left; width: 50px; height: 50px; background: #ccc }
.centered { display: grid; justify-items: center; width: 200px }
.centered div { height: 10px; background: #eee }
</style></head><body>
<h1>Clean page</h1>
<div class="row"><button id="a">Save</button><button id="b">Cancel</button><span>Aligned row</span></div>
<div class="scroll" id="scroller">This line is much wider than the box that scrolls it away</div>
<div style="position: relative; height: 30px">Text <span class="tip">A tooltip over it</span></div>
<ul><li>one</li><li>two</li><li>three</li></ul>
<p style="display: none">hidden <button>never</button></p>
<p style="visibility: hidden">invisible</p>
<button class="sr">skip</button>
<div aria-hidden="true" class="parked"><a href="#">parked</a></div>
<div class="card">Fits</div>
<img src="data:image/gif;base64,R0lGODlhAQABAAAAACH5BAEAAAAALAAAAAABAAEAAAIBRAA7" width="20" height="20" alt="dot">
<div class="float"></div><p>Text that runs beside the float and under its box.</p>
<div style="clear: both" class="centered"><div style="width: 100px"></div><div style="width: 98px"></div><div style="width: 96px"></div></div>
<div class="stack"><span>x</span><span>y</span></div>
</body></html>"##;

/// Pictures that fail without an `<img>`: a CSS background that is a 404 and an icon glyph from a
/// font no `@font-face` declares; and a background that loads.
const ICONS: &str = r##"<!doctype html>
<html><head><meta charset="utf-8"><title>Icons</title>
<style>
body { margin: 0 }
div { width: 30px; height: 30px }
#bg { background: url(/missing-bg.png) }
#fine { background: url(data:image/gif;base64,R0lGODlhAQABAAAAACH5BAEAAAAALAAAAAABAAEAAAIBRAA7) }
.icon { font-family: "Made Up Icons" }
</style></head><body>
<div id="bg"></div><div id="fine"></div>
<i id="ico" class="icon">&#xE900;</i>
<i id="word" class="icon">home</i>
</body></html>"##;

async fn serve() -> String {
    common::serve(HashMap::from([
        ("/defects", Route::html(DEFECTS)),
        ("/icons", Route::html(ICONS)),
        ("/clean", Route::html(CLEAN)),
    ]))
    .await
}

async fn ask(
    browser: &Browser,
    method: &str,
    params: Value,
) -> Result<BrowserAnswer, BrowserFailure> {
    let request = BrowserRequest::parse(method, &params)?;
    let owner = PageOwner::Conversation(ConversationId::parse(CONV).unwrap());
    let access = PageAccess::Limited(OriginRules::default());
    browser.call(owner, access, request).await
}

async fn layout(browser: &Browser, params: Value) -> Result<Layout, BrowserFailure> {
    match ask(browser, "browser.layout", params).await? {
        BrowserAnswer::Layout(layout) => Ok(layout),
        other => panic!("a layout: {other:?}"),
    }
}

async fn open(browser: &Browser, url: String) {
    ask(browser, "browser.open", json!({ "url": url }))
        .await
        .unwrap();
}

fn kind<'a>(layout: &'a Layout, kind: &str) -> Option<&'a LayoutDefect> {
    layout.defects.iter().find(|d| d.kind == kind)
}

/// Whether `kind` was found on the element whose selector is `target`.
fn found(layout: &Layout, kind_name: &str, target: &str) -> bool {
    kind(layout, kind_name).is_some_and(|d| d.examples.iter().any(|e| e.target == target))
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn each_kind_of_defect_is_found_on_the_element_that_has_it() {
    let data = tempfile::tempdir().unwrap();
    let Some(browser) = browser(&data).await else {
        return;
    };
    let site = serve().await;
    open(&browser, format!("{site}/defects")).await;

    let lab = layout(&browser, json!({})).await.unwrap();
    assert_eq!(lab.title, "Layout lab");
    let said = format!("{lab:#?}");
    assert!(found(&lab, "page-overflow", "#wide"), "{said}");
    assert!(found(&lab, "clipped-text", "#clip"), "{said}");
    assert!(found(&lab, "clipped-text", "#clip2"), "{said}");
    assert!(found(&lab, "truncated", "#ell"), "{said}");
    assert!(!found(&lab, "clipped-text", "#ell"), "{said}");
    assert!(found(&lab, "overflowing", "#spill > div.wide"), "{said}");
    assert!(found(&lab, "overlap", "#o1"), "{said}");
    assert!(found(&lab, "covered", "#cov"), "{said}");
    assert!(found(&lab, "off-viewport", "#off"), "{said}");
    assert!(found(&lab, "misaligned", "#m2"), "{said}");
    assert!(
        found(&lab, "misaligned", "#col > div.i:nth-of-type(3)"),
        "{said}"
    );
    for target in ["#gone", "#nosym", "#flat", "#void"] {
        assert!(found(&lab, "broken-image", target), "{target}: {said}");
    }
    for target in ["#fine", "#sprite"] {
        assert!(!found(&lab, "broken-image", target), "{target}: {said}");
    }

    // Worst first, each kind with its count, its words and its examples' boxes.
    let order: Vec<&str> = lab.defects.iter().map(|d| d.kind.as_str()).collect();
    assert_eq!(order.first(), Some(&"page-overflow"), "{order:?}");
    assert_eq!(order.last(), Some(&"truncated"), "{order:?}");
    let broken = kind(&lab, "broken-image").unwrap();
    assert_eq!(broken.count, 4);
    assert!(broken.help.contains("did not load"));
    let clip = &kind(&lab, "clipped-text").unwrap().examples[0];
    assert_eq!((clip.x, clip.y, clip.width, clip.height), (0, 0, 80, 20));
    assert!(lab.checked.elements > 15 && lab.checked.interactive >= 2 && lab.checked.images >= 2);
    assert!(!lab.checked.capped);
    // From an agent's page the summaries, which quote the page, come marked.
    assert!(clip.summary.starts_with(UNTRUSTED_OPEN), "{}", clip.summary);

    // A selector scopes the check to what it names.
    let scoped = layout(&browser, json!({ "selector": "#clip" }))
        .await
        .unwrap();
    let kinds: Vec<&str> = scoped.defects.iter().map(|d| d.kind.as_str()).collect();
    assert_eq!(kinds, ["clipped-text"], "{scoped:#?}");
    assert_eq!(scoped.checked.elements, 1);
    let missing = layout(&browser, json!({ "selector": "nav" })).await;
    assert!(matches!(missing, Err(BrowserFailure::Failed(m)) if m.contains("no element")));
    let invalid = layout(&browser, json!({ "selector": "[[" })).await;
    assert!(matches!(invalid, Err(BrowserFailure::Failed(m)) if m.contains("not a valid")));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn failed_backgrounds_and_missing_icon_fonts_are_found() {
    let data = tempfile::tempdir().unwrap();
    let Some(browser) = browser(&data).await else {
        return;
    };
    let site = serve().await;
    open(&browser, format!("{site}/icons")).await;

    let icons = layout(&browser, json!({})).await.unwrap();
    let said = format!("{icons:#?}");
    assert!(found(&icons, "broken-image", "#bg"), "{said}");
    assert!(found(&icons, "broken-image", "#ico"), "{said}");
    assert_eq!(kind(&icons, "broken-image").unwrap().count, 2, "{said}");
    assert!(icons.defects.len() == 1, "{said}");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_page_with_nothing_wrong_answers_no_defect_and_what_it_checked() {
    let data = tempfile::tempdir().unwrap();
    let Some(browser) = browser(&data).await else {
        return;
    };
    let site = serve().await;
    open(&browser, format!("{site}/clean")).await;

    let clean = layout(&browser, json!({})).await.unwrap();
    assert!(clean.defects.is_empty(), "{clean:#?}");
    assert!(clean.checked.elements >= 10, "{clean:#?}");
    assert!(clean.checked.interactive >= 2 && clean.checked.text >= 5);
}
