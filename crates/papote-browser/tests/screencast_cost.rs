//! What each way of carrying a frame to the shell costs (piece 9: binary WebSocket frames or
//! base64 in JSON). Ignored by default: it measures and prints, it asserts nothing of the
//! numbers. Run it with `cargo test -p papote-browser --release --test screencast_cost --
//! --ignored --nocapture`.
//!
//! It takes a real frame of a busy page at 1280×800, then measures, in Rust, decoding its
//! base64 (what a binary frame would need first, since CDP sends base64) and writing the JSON
//! notification, and, in the same Chromium engine the shell's WebView2 runs on, what the shell
//! would do with each: base64 → bytes → bitmap, or bytes → bitmap.

#![allow(clippy::unwrap_used, clippy::expect_used)] // a failing unwrap is a failing test

mod common;

use base64::Engine as _;
use common::{Route, browser};
use papote_core::plugin::browser::screencast::{CastSettings, Frame, FrameSink, StreamId};
use papote_core::plugin::browser::{BrowserAnswer, BrowserRequest, BrowserSource, PageOwner};
use serde_json::json;
use std::collections::HashMap;
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::sync::mpsc;

struct Recorder(mpsc::UnboundedSender<Frame>);

impl FrameSink for Recorder {
    fn frame(&self, _stream: StreamId, frame: &Frame) -> bool {
        self.0.send(frame.clone()).is_ok()
    }

    fn live(&self, _stream: StreamId, _live: bool) -> bool {
        true
    }
}

/// A busy page: text in several sizes over a gradient, a photo-like canvas of noise.
const BUSY: &str = r#"<!doctype html><html><head><title>Busy</title><style>
body{margin:0;font:15px/1.4 Segoe UI,sans-serif;background:linear-gradient(135deg,#fafafa,#d8e4f0)}
main{columns:3;padding:16px}h2{font-size:22px}canvas{float:right;margin:8px}
</style></head><body><canvas id="c" width="420" height="300"></canvas><main id="m"></main><script>
const words='the quick brown fox jumps over a lazy dog while Papote streams each frame'.split(' ');
let html='';for(let i=0;i<60;i++){html+='<h2>Section '+i+'</h2><p>';
for(let j=0;j<60;j++)html+=words[(i*7+j*3)%words.length]+' ';html+='</p>';}
document.getElementById('m').innerHTML=html;
const c=document.getElementById('c').getContext('2d');const img=c.createImageData(420,300);
for(let i=0;i<img.data.length;i+=4){const v=(Math.sin(i/900)*80+Math.random()*90)|0;
img.data[i]=v+60;img.data[i+1]=v+30;img.data[i+2]=v;img.data[i+3]=255;}c.putImageData(img,0,0);
</script></body></html>"#;

/// Times the shell's two ways, 200 times each, on the frame in `localStorage`.
const MEASURE: &str = r#"<!doctype html><html><head><title>Measure</title></head><body>
<pre id="out">running</pre><script>
(async () => {
  const b64 = localStorage.getItem('frame');
  const note = JSON.stringify({jsonrpc:'2.0',method:'screencast.frame',
    params:{stream:1,frame:1,mime:'image/jpeg',data:b64,meta:{deviceWidth:1280}}});
  const bin = Uint8Array.from(atob(b64), c => c.charCodeAt(0));
  const N = 200;
  const time = async (f) => { for (let i = 0; i < 10; i++) await f();
    const t = performance.now(); for (let i = 0; i < N; i++) await f();
    return ((performance.now() - t) / N).toFixed(3); };
  const viaJson = await time(async () => {
    const p = JSON.parse(note).params;
    const bytes = Uint8Array.from(atob(p.data), c => c.charCodeAt(0));
    (await createImageBitmap(new Blob([bytes], {type: p.mime}))).close(); });
  const viaFetch = await time(async () => {
    const p = JSON.parse(note).params;
    const blob = await (await fetch('data:' + p.mime + ';base64,' + p.data)).blob();
    (await createImageBitmap(blob)).close(); });
  const viaBinary = await time(async () => {
    const view = new DataView(bin.buffer); view.getUint32(0);
    (await createImageBitmap(new Blob([bin], {type: 'image/jpeg'}))).close(); });
  const viaNative = typeof Uint8Array.fromBase64 === 'function' ? await time(async () => {
    const p = JSON.parse(note).params;
    (await createImageBitmap(new Blob([Uint8Array.fromBase64(p.data)], {type: p.mime}))).close();
  }) : 'absent';
  const parseOnly = await time(async () => { JSON.parse(note); });
  const atobOnly = await time(async () => { Uint8Array.from(atob(b64), c => c.charCodeAt(0)); });
  document.getElementById('out').textContent = 'json+atob+bitmap ' + viaJson +
    ' ms; json+fetch(data:)+bitmap ' + viaFetch + ' ms; json+Uint8Array.fromBase64+bitmap ' + viaNative + ' ms; binary+bitmap ' + viaBinary +
    ' ms; JSON.parse ' + parseOnly + ' ms; atob to bytes ' + atobOnly + ' ms';
  document.title = 'done';
})();
</script></body></html>"#;

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "measures and prints; run by hand"]
async fn what_a_frame_costs_each_way() {
    let data = tempfile::tempdir().expect("a folder");
    let Some(browser) = browser(&data).await else {
        return;
    };
    let site = common::serve(HashMap::from([
        ("/busy", Route::html(BUSY)),
        ("/measure", Route::html(MEASURE)),
    ]))
    .await;
    let person = PageOwner::Person;
    let ask = |params: serde_json::Value| {
        let request = BrowserRequest::parse(
            params["method"].as_str().expect("a method"),
            &params["params"],
        )
        .expect("params");
        browser.call(person.clone(), common::access_of(&person), request)
    };
    ask(json!({ "method": "browser.open", "params": { "url": format!("{site}/busy") } }))
        .await
        .expect("open");
    let (tx, mut rx) = mpsc::unbounded_channel();
    let casts = browser.screencasts();
    let mut sizes = Vec::new();
    let mut sample = None;
    for quality in [50u8, 70, 85] {
        let settings = CastSettings::new(1280, 800, Some(quality)).expect("settings");
        let w = casts
            .watch(person.clone(), settings, Arc::new(Recorder(tx.clone())))
            .expect("watch");
        let frame = tokio::time::timeout(Duration::from_secs(10), rx.recv())
            .await
            .expect("a frame in time")
            .expect("a frame");
        casts.stop(w.stream);
        sizes.push((quality, frame.data.len()));
        if quality == 70 {
            sample = Some(frame);
        }
        // Lets the stop reach the browser before the next start.
        tokio::time::sleep(Duration::from_millis(300)).await;
    }
    let frame = sample.expect("the quality 70 frame");
    let b64 = &*frame.data;
    let engine = base64::engine::general_purpose::STANDARD;
    let bytes = engine.decode(b64).expect("base64");
    for (quality, len) in &sizes {
        println!(
            "1280×800 busy page, quality {quality}: {} bytes as base64, {} as bytes",
            len,
            len / 4 * 3
        );
    }

    const N: u32 = 1000;
    let t = Instant::now();
    for _ in 0..N {
        std::hint::black_box(engine.decode(b64.as_bytes()).expect("base64"));
    }
    let decode = t.elapsed() / N;
    let t = Instant::now();
    for _ in 0..N {
        let note = json!({ "jsonrpc": "2.0", "method": "screencast.frame",
            "params": { "stream": 1, "frame": frame.number, "mime": "image/jpeg",
                "data": b64, "meta": frame.meta } })
        .to_string();
        std::hint::black_box(note);
    }
    let write = t.elapsed() / N;
    println!(
        "Rust, per frame: base64 decode {decode:?} (binary's extra step), JSON notification \
         written {write:?} (base64's only step), {} bytes decoded",
        bytes.len()
    );

    let mut storage = serde_json::Map::new();
    storage.insert("frame".into(), json!(b64));
    ask(json!({ "method": "browser.open", "params": {
        "url": format!("{site}/measure"), "localStorage": storage } }))
    .await
    .expect("open the measure page");
    ask(json!({ "method": "browser.wait_for", "params": { "text": "binary+bitmap", "timeoutMs": 60000 } }))
        .await
        .expect("measured");
    let BrowserAnswer::Read(read) = ask(json!({ "method": "browser.read",
        "params": { "selector": "#out" } }))
    .await
    .expect("read") else {
        panic!("a read")
    };
    println!("Chromium (the shell's engine), per frame: {}", read.text);
}
