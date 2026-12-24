//! The `screencast.*` methods over the WebSocket, on the real engine (Browser plugin, piece 9):
//! a plugin granted `browser` whose tab acts for the person opens the person's page through its
//! backend (the plugin-runner's test component, whose `browser` handler relays a `browser.*`
//! request), then the shell watches it as a stream of frames: paced by `screencast.ack`, to the
//! connection that started it only, ended by `screencast.stop`. A view that may not see the
//! page is refused. Needs the runner built (testing the whole workspace builds it) and, on
//! Windows, Edge or Chrome; elsewhere a machine with no Chromium-based browser skips.

use crate::common;

use base64::Engine as _;
use common::*;
use papote_plugin_host::Catalog;
use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use std::time::Duration;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;

/// A page that changes every animation frame.
const MOVING: &str = r#"<!doctype html><html><head><title>Moving</title>
<style>html,body{margin:0;height:100%;background:#c00}#n{font:80px sans-serif;color:#fff}</style>
</head><body><div id="n">0</div><script>
let n = 0; const el = document.getElementById('n');
(function tick() { el.textContent = String(++n); requestAnimationFrame(tick); })();
</script></body></html>"#;

/// Serves `page` at every path; answers its address.
pub(crate) async fn serve(page: &'static str) -> String {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = format!("http://{}", listener.local_addr().unwrap());
    tokio::spawn(async move {
        while let Ok((mut socket, _)) = listener.accept().await {
            tokio::spawn(async move {
                let mut buffer = [0u8; 4096];
                let mut seen = Vec::new();
                while !seen.windows(4).any(|w| w == b"\r\n\r\n") {
                    match socket.read(&mut buffer).await {
                        Ok(0) | Err(_) => return,
                        Ok(n) => seen.extend_from_slice(&buffer[..n]),
                    }
                }
                let answer = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: text/html\r\nContent-Length: {}\r\n\
                     Connection: close\r\n\r\n{page}",
                    page.len()
                );
                let _ = socket.write_all(answer.as_bytes()).await;
                let _ = socket.shutdown().await;
            });
        }
    });
    address
}

/// A plugin folder `id` under `root`: the runner's test component, `permissions`, and two tabs,
/// `browser` acting for the person (when `permissions` asks for `browser.person`, which the
/// reader requires of it) and `notes` not.
pub(crate) fn plugin(root: &Path, id: &str, permissions: Value) {
    let acts = permissions["host"]
        .as_array()
        .is_some_and(|h| h.iter().any(|c| c == "browser.person"));
    let dir = root.join(id);
    std::fs::create_dir_all(dir.join("views")).unwrap();
    let component = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../papote-plugin-runner/tests/fixtures/test-plugin.wasm");
    std::fs::copy(component, dir.join("backend.wasm")).unwrap();
    std::fs::write(dir.join("views/tab.js"), "export {};").unwrap();
    let manifest = json!({
        "id": id, "name": id, "version": "1.0.0", "api": 1,
        "backend": { "kind": "wasm", "component": "backend.wasm" },
        "permissions": permissions,
        "contribute": { "shell.tab": [
            { "id": "browser", "title": "Browser", "view": "views/tab.js", "actsForPerson": acts },
            { "id": "notes", "title": "Notes", "view": "views/tab.js" },
        ] },
    });
    std::fs::write(dir.join("plugin.json"), manifest.to_string()).unwrap();
}

pub(crate) fn start(plugin: &str, view: &str, page: Value) -> Value {
    json!({ "workspace": "default", "plugin": plugin, "view": view, "page": page,
            "maxWidth": 640, "maxHeight": 400 })
}

/// The next `screencast.frame` within `wait`, or `None`; other messages are kept.
async fn frame_within(c: &mut Client, wait: Duration) -> Option<Value> {
    tokio::time::timeout(wait, c.notification("screencast.frame"))
        .await
        .ok()
        .map(|n| n["params"].clone())
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_shell_watches_a_page_paced_by_its_acknowledgements() {
    if let Err(e) = papote_browser::find(None).await {
        assert!(!cfg!(windows), "no browser on Windows: {e}");
        println!("skipped: {e}");
        return;
    }
    let tmp = tempfile::tempdir().unwrap();
    let plugins = tmp.path().join("plugins");
    plugin(
        &plugins,
        "viewer",
        json!({ "host": ["browser", "browser.person"] }),
    );
    plugin(&plugins, "ungranted", json!({}));
    let (catalog, warnings) = Catalog::load(&[plugins]);
    assert!(warnings.is_empty(), "{warnings:?}");
    let (port, _provider) = start_sandboxed(catalog, sandbox(&tmp.path().join("app"))).await;
    let mut c = Client::connect(port).await;
    c.hello().await;

    // Who may watch: the granted plugin's tab acting for the person, not its other tab, not an
    // ungranted plugin's, not a view it does not declare; an agent's page of an unknown
    // conversation is not found.
    let person = json!("person");
    let refused = |reply: &Value, code: i64, words: &str| {
        assert_eq!(reply["error"]["code"], code, "{reply}");
        let message = reply["error"]["message"].as_str().unwrap();
        assert!(message.contains(words), "{message}");
    };
    let r = c
        .call(
            "screencast.start",
            start("viewer", "shell.tab:notes", person.clone()),
        )
        .await;
    refused(&r, -32002, "does not act for the person");
    let r = c
        .call(
            "screencast.start",
            start("ungranted", "shell.tab:browser", person.clone()),
        )
        .await;
    refused(&r, -32002, "not granted the browser");
    let r = c
        .call(
            "screencast.start",
            start("viewer", "shell.tab:forged", person.clone()),
        )
        .await;
    refused(&r, -32602, "declares no view shell.tab:forged");
    let ghost = json!({ "conversation": "c_01HZX3K9Q4M7T2B8C5D6E7F8G9" });
    let r = c
        .call(
            "screencast.start",
            start("viewer", "shell.tab:browser", ghost),
        )
        .await;
    assert_eq!(r["error"]["data"]["reason"], "unknown-conversation", "{r}");
    let mut big = start("viewer", "shell.tab:browser", person.clone());
    big["maxWidth"] = json!(5000);
    refused(&c.call("screencast.start", big).await, -32602, "maxWidth");

    // An agent's page of this workspace: allowed, waiting for its page.
    let conversation = c.create().await;
    let agent = json!({ "conversation": conversation });
    let r = c
        .call(
            "screencast.start",
            start("viewer", "shell.tab:browser", agent),
        )
        .await;
    assert_eq!(r["result"]["live"], false, "{r}");
    let agent_stream = r["result"]["stream"].clone();

    // The person's page, opened by the plugin's backend for its Browser tab.
    let site = serve(MOVING).await;
    let open = json!({ "workspace": "default", "plugin": "viewer", "view": "shell.tab:browser",
        "handler": "browser",
        "args": { "method": "browser.open", "params": { "url": format!("{site}/moving") } } });
    // Starts the browser, cold: longer than a message usually takes, more so under coverage.
    let opened = c
        .call_within("plugin.call", open, Duration::from_secs(60))
        .await;
    assert!(opened.get("error").is_none(), "{opened}");
    let r = c
        .call(
            "screencast.start",
            start("viewer", "shell.tab:browser", person),
        )
        .await;
    assert_eq!(r["result"]["live"], true, "{r}");
    let stream = r["result"]["stream"].clone();

    // A frame: a JPEG within 640×400, of a page that took the stream's size (ratio 1).
    let first = frame_within(&mut c, Duration::from_secs(10))
        .await
        .expect("a frame");
    assert_eq!(first["stream"], stream);
    assert_eq!(first["mime"], "image/jpeg");
    assert_eq!(first["meta"]["deviceWidth"], 640.0);
    assert_eq!(first["meta"]["deviceHeight"], 400.0);
    let jpeg = base64::engine::general_purpose::STANDARD
        .decode(first["data"].as_str().unwrap())
        .unwrap();
    assert_eq!(&jpeg[..2], &[0xFF, 0xD8]);

    // Paced: nothing more until acknowledged, though the page changes every frame.
    assert!(
        frame_within(&mut c, Duration::from_millis(1200))
            .await
            .is_none()
    );
    // Another connection can neither acknowledge nor stop it, and gets none of its frames.
    let mut other = Client::connect(port).await;
    other.hello().await;
    let ack = json!({ "stream": stream, "frame": first["frame"] });
    let r = other.call("screencast.ack", ack.clone()).await;
    assert_eq!(r["error"]["code"], -32001, "{r}");
    let r = other
        .call("screencast.stop", json!({ "stream": stream }))
        .await;
    assert_eq!(r["error"]["code"], -32001, "{r}");
    // Acknowledged: the next frame comes.
    let r = c.call("screencast.ack", ack).await;
    assert!(r.get("error").is_none(), "{r}");
    let next = frame_within(&mut c, Duration::from_secs(5))
        .await
        .expect("the next frame");
    assert!(next["frame"].as_u64() > first["frame"].as_u64(), "{next}");
    assert!(
        other
            .notes
            .iter()
            .all(|n| n["method"] != "screencast.frame")
    );

    // Stopped: no more frames, even acknowledged.
    let r = c.call("screencast.stop", json!({ "stream": stream })).await;
    assert_eq!(r["result"]["stopped"], true, "{r}");
    let r = c
        .call(
            "screencast.ack",
            json!({ "stream": stream, "frame": next["frame"] }),
        )
        .await;
    assert_eq!(r["error"]["code"], -32001, "{r}");
    c.notes.retain(|n| n["method"] != "screencast.frame");
    assert!(
        frame_within(&mut c, Duration::from_millis(1200))
            .await
            .is_none()
    );
    let r = c
        .call("screencast.stop", json!({ "stream": agent_stream }))
        .await;
    assert_eq!(r["result"]["stopped"], true, "{r}");
}
