//! The `papote-frame` scheme: the render frame's loader page (wiki: Diagrams plugin › The core:
//! render frames).
//!
//! A plugin's render frame (a `shell.fence` entry's `frame`) runs in a hidden iframe of the
//! shell, in a realm of its own: the main frame's `Object.prototype` is frozen (`FREEZE_SCRIPT`
//! in `main.rs`, main frame only; Tauri's own `freezePrototype` is off because it reaches every
//! frame), which breaks libraries such as Mermaid. This scheme serves **one static
//! page and its script**, the same for every plugin; the shell fetches the plugin's module with
//! `plugin.view` and posts its text to the loader, which imports it from a Blob URL of its own.
//! So the app never knows where plugins live and the server needs no HTTP route.
//!
//! The page carries its own Content-Security-Policy, not the app's: `sandbox allow-scripts` (an
//! opaque origin even if the iframe forgot its `sandbox` attribute), no request of any kind
//! (`default-src 'none'`, no `connect-src`), scripts from this scheme and Blob URLs only, and
//! framed by the shell's origins alone.
//!
//! The loader's messages, all `{ papoteFrame: 1, kind, … }`, only to and from `window.parent`:
//! - frame → shell `ready { frozen }` once it runs (`frozen`: whether its `Object.prototype`
//!   is frozen after all, which the shell reports instead of drawing);
//! - shell → frame `load { source }` (once), answered `loaded` or `failed { error }`; the module
//!   must export `draw({ lang, source, theme })` returning an SVG string or `{ svg }`;
//! - shell → frame `draw { id, lang, source, theme }`, answered `drawn { id, svg }` or
//!   `drawn { id, error }`, one draw at a time in the order asked.
//!
//! The shell still cleans every SVG before it meets the page; nothing here is trusted.

use std::borrow::Cow;
use tauri::http::{Request, Response, StatusCode, header};

/// The scheme's name, registered in `main.rs`.
pub(crate) const SCHEME: &str = "papote-frame";

/// The scheme's origin as the webview names it: `http://<scheme>.localhost` on Windows (and
/// Android), `<scheme>://localhost` elsewhere. Both are listed wherever an origin is named, so
/// one policy fits every platform.
const ORIGINS: &str = "http://papote-frame.localhost papote-frame://localhost";

/// The shell's origins, the only pages allowed to frame the loader: the built shell on Windows
/// and elsewhere, and `dev_origin`, the Vite dev server a debug build loads
/// ([`crate::main_window::dev_origin`], from `tauri.conf.json`'s `devUrl`).
fn ancestors(dev_origin: Option<&str>) -> String {
    let built = "http://tauri.localhost https://tauri.localhost tauri://localhost";
    match dev_origin {
        Some(dev) => format!("{built} {dev}"),
        None => built.to_owned(),
    }
}

/// The loader page's policy; `dev_origin` as for [`ancestors`].
pub(crate) fn policy(dev_origin: Option<&str>) -> String {
    format!(
        "sandbox allow-scripts; default-src 'none'; script-src {ORIGINS} blob:; \
         style-src 'unsafe-inline'; img-src data: blob:; font-src data:; base-uri 'none'; \
         form-action 'none'; frame-ancestors {}",
        ancestors(dev_origin)
    )
}

const PAGE: &str = r#"<!doctype html>
<html><head><meta charset="utf-8"><title>Papote render frame</title></head>
<body><script src="loader.js"></script></body></html>
"#;

const LOADER: &str = r#""use strict";
(() => {
  let module = null;
  let loading = false;
  let queue = Promise.resolve();
  const reply = (body) => window.parent.postMessage(Object.assign({ papoteFrame: 1 }, body), "*");
  const why = (e) => String(e && typeof e.message === "string" ? e.message : e).slice(0, 2000);
  async function load(source) {
    const url = URL.createObjectURL(new Blob([source], { type: "text/javascript" }));
    let loaded;
    try { loaded = await import(url); } finally { URL.revokeObjectURL(url); }
    if (typeof loaded.draw !== "function") throw new Error("The frame module exports no draw function.");
    module = loaded;
  }
  async function draw(m) {
    if (module === null) throw new Error("No frame module is loaded.");
    const out = await module.draw({ lang: m.lang, source: m.source, theme: m.theme });
    const svg = typeof out === "string" ? out : out && out.svg;
    if (typeof svg !== "string") throw new Error("The frame module answered no SVG.");
    return svg;
  }
  window.addEventListener("message", (event) => {
    if (event.source !== window.parent) return;
    const m = event.data;
    if (m === null || typeof m !== "object" || m.papoteFrame !== 1) return;
    if (m.kind === "load" && typeof m.source === "string" && module === null && !loading) {
      loading = true;
      load(m.source).then(
        () => reply({ kind: "loaded" }),
        (e) => { loading = false; reply({ kind: "failed", error: why(e) }); },
      );
    } else if (m.kind === "draw" && typeof m.id === "number" && typeof m.lang === "string" && typeof m.source === "string") {
      const id = m.id;
      queue = queue.then(() => draw(m)).then(
        (svg) => reply({ kind: "drawn", id, svg }),
        (e) => reply({ kind: "drawn", id, error: why(e) }),
      );
    }
  });
  reply({ kind: "ready", frozen: Object.isFrozen(Object.prototype) });
})();
"#;

/// What the scheme answers for `path`: the page, its script, or 404. Only `GET` is served.
pub(crate) fn answer(method: &str, path: &str) -> (StatusCode, &'static str, &'static [u8]) {
    if method != "GET" {
        return (StatusCode::METHOD_NOT_ALLOWED, "text/plain", b"");
    }
    match path {
        "/" | "/index.html" => (StatusCode::OK, "text/html; charset=utf-8", PAGE.as_bytes()),
        "/loader.js" => (
            StatusCode::OK,
            "text/javascript; charset=utf-8",
            LOADER.as_bytes(),
        ),
        _ => (StatusCode::NOT_FOUND, "text/plain", b""),
    }
}

/// The scheme's handler: [`answer`] with the page's policy and no caching or sniffing.
/// `dev_origin` as for [`ancestors`].
pub(crate) fn respond(
    request: &Request<Vec<u8>>,
    dev_origin: Option<&str>,
) -> Response<Cow<'static, [u8]>> {
    let (status, content_type, body) = answer(request.method().as_str(), request.uri().path());
    Response::builder()
        .status(status)
        .header(header::CONTENT_TYPE, content_type)
        .header(header::CONTENT_SECURITY_POLICY, policy(dev_origin))
        .header(header::X_CONTENT_TYPE_OPTIONS, "nosniff")
        .header(header::CACHE_CONTROL, "no-store")
        .header("Cross-Origin-Resource-Policy", "cross-origin")
        .body(Cow::Borrowed(body))
        .unwrap_or_else(|_| Response::new(Cow::Borrowed(&[][..])))
}

#[cfg(test)]
#[path = "frame_protocol_tests.rs"]
mod tests;
