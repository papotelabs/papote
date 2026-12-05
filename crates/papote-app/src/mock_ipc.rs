//! Calls the app's commands as the shell does, through IPC, on Tauri's mock runtime: no real
//! window, no network. For the commands' own checks (the main window only, the refusals).

use serde_json::Value;
use tauri::test::{INVOKE_KEY, MockRuntime, get_ipc_response};
use tauri::webview::InvokeRequest;
use tauri::{App, WebviewWindow, WebviewWindowBuilder};

/// A window of `app` labelled `label` (`main` is Papote's main window).
pub fn window(app: &App<MockRuntime>, label: &str) -> WebviewWindow<MockRuntime> {
    WebviewWindowBuilder::new(app, label, Default::default())
        .build()
        .unwrap_or_else(|e| panic!("window {label}: {e}"))
}

/// Invokes command `cmd` with the arguments `args` from `window`: its answer, or its error, as
/// JSON.
pub fn invoke(window: &WebviewWindow<MockRuntime>, cmd: &str, args: Value) -> Result<Value, Value> {
    let request = InvokeRequest {
        cmd: cmd.into(),
        callback: tauri::ipc::CallbackFn(0),
        error: tauri::ipc::CallbackFn(1),
        url: "http://tauri.localhost"
            .parse()
            .unwrap_or_else(|e| panic!("{e}")),
        body: tauri::ipc::InvokeBody::Json(args),
        headers: Default::default(),
        invoke_key: INVOKE_KEY.to_string(),
    };
    get_ipc_response(window, request).map(|body| {
        body.deserialize::<Value>()
            .unwrap_or_else(|e| panic!("{cmd}: {e}"))
    })
}
