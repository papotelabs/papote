//! Who may call the app's own commands: the shell's page in the main window, and nothing else.
//!
//! Two checks, each with its own reach:
//!
//! - [`main_only`]: every command answers the window labelled [`MAIN`] only (the capability
//!   grants the commands to it alone; the check holds even if a capability grew).
//! - [`shell_only`], around the whole command handler: a request that carries an `Origin` must
//!   come from the main page's own origin. A plugin's render frame ([`crate::frame_protocol`])
//!   runs inside the main webview, so it has the main window's label; today it is kept from IPC
//!   by its policy (`default-src 'none'`), its sandboxed opaque origin (Tauri refuses an
//!   `Origin: null`) and wry hearing the top frame's messages only. Were one of those to change,
//!   its requests would carry its own origin (`http://papote-frame.localhost`, which Tauri counts
//!   as local because the scheme is registered) and this check refuses them before any command
//!   runs. A request without an `Origin` (the `postMessage` path, which only the top frame
//!   reaches) is let through: there is nothing to compare.

use crate::MAIN;
use tauri::ipc::Invoke;
use tauri::webview::Url;
use tauri::{Manager, Runtime};

/// The Vite dev server's origin (`tauri.conf.json`'s `devUrl`) in a debug build that loads it;
/// none otherwise. The shell's page has this origin in development: the server is told to allow
/// it (`--allow-origin`), and the render frames' policy lets it frame them.
pub(crate) fn dev_origin(config: &tauri::Config) -> Option<String> {
    if !(cfg!(debug_assertions) && tauri::is_dev()) {
        return None;
    }
    let url = config.build.dev_url.as_ref()?;
    Some(url.origin().ascii_serialization())
}

/// What a request from another origin than the shell's page is answered.
pub(crate) const NOT_THE_SHELL: &str = "Only Papote's own page may call Papote's commands.";

/// `Ok` for the main window; else the sentence "Only Papote's main window may {what}.".
pub(crate) fn main_only(label: &str, what: &str) -> Result<(), String> {
    if label == MAIN {
        Ok(())
    } else {
        Err(format!("Only Papote's main window may {what}."))
    }
}

/// The scheme, host and port of `u`, which is what makes two origins the same. Compared by
/// parts, as `Url::origin` makes every `tauri://` origin opaque and unequal to itself.
fn origin_parts(u: &Url) -> (String, Option<String>, Option<u16>) {
    (
        u.scheme().to_owned(),
        u.host_str().map(str::to_ascii_lowercase),
        u.port_or_known_default(),
    )
}

/// Whether a request whose `Origin` header is `origin` comes from the page at `page`: true
/// without an `Origin`; else only when both name the same scheme, host and port.
pub(crate) fn from_the_page(page: Option<&Url>, origin: Option<&str>) -> bool {
    let Some(origin) = origin else {
        return true;
    };
    let (Some(page), Ok(origin)) = (page, Url::parse(origin)) else {
        return false;
    };
    origin_parts(page) == origin_parts(&origin)
}

/// The origins the shell's own page has, fixed by the build and not read from the window: the
/// Vite dev server's in a debug build that loads it, and the ones the app's embedded pages are
/// served from (`tauri://localhost`; `http://tauri.localhost` and its `https` form on Windows).
/// A window that went somewhere else is never one of them.
pub(crate) fn shell_origins(config: &tauri::Config) -> Vec<Url> {
    let dev = dev_origin(config);
    dev.iter()
        .map(String::as_str)
        .chain([
            "tauri://localhost",
            "http://tauri.localhost",
            "https://tauri.localhost",
        ])
        .filter_map(|origin| Url::parse(origin).ok())
        .collect()
}

/// Whether `url` is a page of the shell's own origin ([`shell_origins`]).
pub(crate) fn is_shell_url(config: &tauri::Config, url: &Url) -> bool {
    shell_origins(config)
        .iter()
        .any(|shell| origin_parts(shell) == origin_parts(url))
}

/// Whether a request whose `Origin` header is `origin` comes from the shell's own origin: true
/// without an `Origin`, as [`from_the_page`].
pub(crate) fn from_the_shell(config: &tauri::Config, origin: Option<&str>) -> bool {
    origin.is_none()
        || shell_origins(config)
            .iter()
            .any(|shell| from_the_page(Some(shell), origin))
}

/// Wraps the app's command handler (`tauri::generate_handler!`): a request whose `Origin` is not
/// the shell's own ([`shell_origins`], fixed: not the page the webview shows now, which a
/// navigation could have changed) is refused with [`NOT_THE_SHELL`] before any command runs.
pub(crate) fn shell_only<R: Runtime>(
    handler: impl Fn(Invoke<R>) -> bool + Send + Sync + 'static,
) -> impl Fn(Invoke<R>) -> bool + Send + Sync + 'static {
    move |invoke| {
        let origin = invoke
            .message
            .headers()
            .get("origin")
            .map(|v| v.to_str().unwrap_or("not text"));
        let config = invoke.message.webview_ref().app_handle().config();
        if from_the_shell(config, origin) {
            handler(invoke)
        } else {
            invoke.resolver.reject(NOT_THE_SHELL);
            true
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mock_ipc::{invoke, invoke_from, window};
    use serde_json::json;
    use tauri::test::{mock_builder, mock_context, noop_assets};

    fn url(text: &str) -> Url {
        Url::parse(text).unwrap_or_else(|e| panic!("{text}: {e}"))
    }

    #[test]
    fn only_the_main_window_passes_and_the_refusal_says_what() {
        assert_eq!(main_only(MAIN, "restart Papote"), Ok(()));
        for other in ["", "main ", "MAIN", "settings", "plugin:evil"] {
            assert_eq!(
                main_only(other, "restart Papote"),
                Err("Only Papote's main window may restart Papote.".into()),
                "{other:?}"
            );
        }
    }

    #[test]
    fn a_request_from_the_pages_own_origin_or_without_one_passes() {
        let release = url("http://tauri.localhost/w/demo/chat");
        assert!(from_the_page(Some(&release), None));
        assert!(from_the_page(None, None), "nothing to compare");
        assert!(from_the_page(
            Some(&release),
            Some("http://tauri.localhost")
        ));
        assert!(from_the_page(
            Some(&release),
            Some("http://TAURI.localhost:80")
        ));
        let mac = url("tauri://localhost/index.html");
        assert!(from_the_page(Some(&mac), Some("tauri://localhost")));
        let dev = url("http://localhost:1420/w/dev/chat");
        assert!(from_the_page(Some(&dev), Some("http://localhost:1420")));
    }

    #[test]
    fn a_render_frame_or_any_other_origin_is_refused() {
        let page = url("http://tauri.localhost/");
        for other in [
            "http://papote-frame.localhost",
            "papote-frame://localhost",
            "null",
            "http://tauri.localhost:8080",
            "https://tauri.localhost",
            "http://localhost:1420",
            "",
            "not text",
        ] {
            assert!(!from_the_page(Some(&page), Some(other)), "{other:?}");
        }
        assert!(
            !from_the_page(None, Some("http://tauri.localhost")),
            "a page that cannot be read"
        );
    }

    #[test]
    fn only_the_shells_fixed_origins_are_the_shell() {
        let context = mock_context::<tauri::test::MockRuntime, _>(noop_assets());
        let config = context.config();
        for own in [
            "tauri://localhost/index.html",
            "http://tauri.localhost/w/dev",
            "https://tauri.localhost/",
        ] {
            assert!(is_shell_url(config, &url(own)), "{own}");
        }
        for other in [
            "https://example.com/",
            "http://tauri.localhost:8080/",
            "http://papote-frame.localhost/",
            "data:text/html,x",
            "about:blank",
        ] {
            assert!(!is_shell_url(config, &url(other)), "{other}");
        }
        assert!(from_the_shell(config, None));
        assert!(from_the_shell(config, Some("http://tauri.localhost")));
        assert!(!from_the_shell(config, Some("https://example.com")));
    }

    #[tauri::command]
    fn ping() -> &'static str {
        "pong"
    }

    #[test]
    fn the_guard_refuses_a_frames_request_before_the_command_runs() {
        let app = mock_builder()
            .invoke_handler(shell_only(tauri::generate_handler![ping]))
            .build(mock_context(noop_assets()))
            .unwrap_or_else(|e| panic!("{e}"));
        let main = window(&app, MAIN);
        let page = main.url().unwrap_or_else(|e| panic!("{e}"));
        let own = page.origin().ascii_serialization();
        // An opaque origin serializes as "null": build the page's own by hand then.
        let own = if own == "null" {
            format!(
                "{}://{}",
                page.scheme(),
                page.host_str().unwrap_or_default()
            )
        } else {
            own
        };
        assert_eq!(invoke(&main, "ping", json!({})), Ok(json!("pong")));
        assert_eq!(
            invoke_from(&main, &own, "ping", json!({})),
            Ok(json!("pong"))
        );
        assert_eq!(
            invoke_from(&main, "http://papote-frame.localhost", "ping", json!({})),
            Err(json!(NOT_THE_SHELL))
        );
    }
}
