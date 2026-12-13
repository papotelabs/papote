//! Calls the app's commands as the shell does, through IPC, on Tauri's mock runtime: no real
//! window, no network. For the commands' own checks (the main window only, the refusals).

use serde_json::Value;
use tauri::test::{INVOKE_KEY, MockRuntime, get_ipc_response};
use tauri::webview::InvokeRequest;
use tauri::{App, WebviewWindow, WebviewWindowBuilder};

/// The app's own pages' URL on this system, as Tauri tells local from remote: any other is
/// remote, and a remote page's call to an app command is refused ("not allowed").
#[cfg(windows)]
const LOCAL_URL: &str = "http://tauri.localhost";
#[cfg(not(windows))]
const LOCAL_URL: &str = "tauri://localhost";

/// A window of `app` labelled `label` (`main` is Papote's main window).
pub fn window(app: &App<MockRuntime>, label: &str) -> WebviewWindow<MockRuntime> {
    WebviewWindowBuilder::new(app, label, Default::default())
        .build()
        .unwrap_or_else(|e| panic!("window {label}: {e}"))
}

/// Invokes command `cmd` with the arguments `args` from `window`: its answer, or its error, as
/// JSON.
pub fn invoke(window: &WebviewWindow<MockRuntime>, cmd: &str, args: Value) -> Result<Value, Value> {
    send(window, Default::default(), cmd, args)
}

/// Invokes command `cmd` from `window` as a page of `origin` would through Tauri's `fetch` path,
/// which carries the browser's `Origin` header.
pub fn invoke_from(
    window: &WebviewWindow<MockRuntime>,
    origin: &str,
    cmd: &str,
    args: Value,
) -> Result<Value, Value> {
    let mut headers = tauri::http::HeaderMap::new();
    let origin = tauri::http::HeaderValue::from_str(origin).unwrap_or_else(|e| panic!("{e}"));
    headers.insert(tauri::http::header::ORIGIN, origin);
    send(window, headers, cmd, args)
}

fn send(
    window: &WebviewWindow<MockRuntime>,
    headers: tauri::http::HeaderMap,
    cmd: &str,
    args: Value,
) -> Result<Value, Value> {
    let request = InvokeRequest {
        cmd: cmd.into(),
        callback: tauri::ipc::CallbackFn(0),
        error: tauri::ipc::CallbackFn(1),
        url: LOCAL_URL.parse().unwrap_or_else(|e| panic!("{e}")),
        body: tauri::ipc::InvokeBody::Json(args),
        headers,
        invoke_key: INVOKE_KEY.to_string(),
    };
    get_ipc_response(window, request).map(|body| {
        body.deserialize::<Value>()
            .unwrap_or_else(|e| panic!("{cmd}: {e}"))
    })
}
