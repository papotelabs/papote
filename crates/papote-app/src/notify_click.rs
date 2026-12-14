//! A system notification whose click comes back to the shell: `notify_clickable`, and the
//! shell's answer to that click: `notification_click_ack`.
//!
//! tauri-plugin-notification (2.4.0) hands a desktop notification to the system and never hears
//! of a click on it, so a click did nothing. On Windows this command sends the toast itself,
//! through the same WinRT wrapper the plugin's notify-rust uses (tauri-winrt-notification) and
//! built the same way (same AppUserModelID, same lines, silent: the shell plays its own sound),
//! with an `Activated` handler: a click sends the main window [`EVENT`] with the `tag` the shell
//! gave, a [`NotificationClick`], and the shell opens what the tag names.
//!
//! The window comes to the front only once the shell acknowledges the event with
//! [`notification_click_ack`]: an emitted event may reach the shell after the focus it caused,
//! and the shell would then count the conversation shown until then as seen (and mark it read)
//! on the way to the entry. A click is kept pending in [`PendingFocus`]; the ack focuses the
//! window if one is, and clears it. A shell that never acks (stuck, or older than the ack) gets
//! the focus anyway after [`ACK_WAIT`]. Each click has its number, so the fallback of an older
//! click never acts on a newer one.
//!
//! The handler lives in this process: a click is heard while Papote runs, which is when the
//! shell could open anything. Elsewhere than Windows the notification is the plugin's own, and
//! no click is reported: nothing is emitted, and nothing is ever pending.

use crate::main_window::main_only;
use serde::Serialize;
use std::sync::{Mutex, MutexGuard, PoisonError};
use tauri::{AppHandle, Manager, Runtime, Webview};
use ts_rs::TS;

/// The event a click on a notification sends the main window, with a [`NotificationClick`].
pub(crate) const EVENT: &str = "papote://notification-click";

/// What the refusal says the main window alone may do.
const SHOW: &str = "show a notification";

/// What the ack's refusal says the main window alone may do.
const ACK: &str = "acknowledge a notification's click";

/// How long a click waits for [`notification_click_ack`] before the window comes to the front
/// anyway.
#[cfg(any(windows, test))]
const ACK_WAIT: std::time::Duration = std::time::Duration::from_millis(1500);

/// The payload of the `papote://notification-click` event: which notification was clicked.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub struct NotificationClick {
    /// The `tag` `notify_clickable` was given for it.
    pub tag: String,
}

/// The click whose focus waits for the shell's ack, if any (managed state). Only the latest
/// click is pending: a newer click replaces an older one, whose fallback then finds its number
/// gone and does nothing.
#[derive(Debug, Default)]
pub(crate) struct PendingFocus(Mutex<Clicks>);

#[derive(Debug, Default)]
struct Clicks {
    /// The number of the latest click.
    last: u64,
    /// The click still waiting for its focus.
    pending: Option<u64>,
}

impl PendingFocus {
    fn clicks(&self) -> MutexGuard<'_, Clicks> {
        // Two plain fields: a panic elsewhere cannot leave them half written.
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// A new click, now the pending one: its number, for its fallback.
    #[cfg(any(windows, test))]
    fn start(&self) -> u64 {
        let mut clicks = self.clicks();
        clicks.last = clicks.last.wrapping_add(1);
        clicks.pending = Some(clicks.last);
        clicks.last
    }

    /// Clears the pending click: whether there was one.
    fn take(&self) -> bool {
        self.clicks().pending.take().is_some()
    }

    /// Clears click `click` if it is still the pending one: whether it was.
    #[cfg(any(windows, test))]
    fn take_click(&self, click: u64) -> bool {
        let mut clicks = self.clicks();
        let ours = clicks.pending == Some(click);
        if ours {
            clicks.pending = None;
        }
        ours
    }
}

/// Shows a system notification, `title` over `body`; a click on it sends the main window
/// [`EVENT`] with `tag`, and the window comes to the front on the shell's
/// [`notification_click_ack`] (Windows only: elsewhere a click says nothing).
/// Answers once the system took it, or why it did not.
#[tauri::command]
pub async fn notify_clickable<R: Runtime>(
    webview: Webview<R>,
    title: String,
    body: Option<String>,
    tag: String,
) -> Result<(), String> {
    main_only(webview.label(), SHOW)?;
    let app = webview.app_handle().clone();
    // The system's call blocks: off the async threads, as the plugin's own `notify` is.
    tauri::async_runtime::spawn_blocking(move || show(&app, &title, body.as_deref(), tag))
        .await
        .map_err(|e| failed(&e))?
}

/// The shell heard [`EVENT`]: the window comes to the front if a click is pending, and the
/// click's fallback is cancelled. With none pending (a repeat, a click already focused by its
/// fallback) it does nothing and still succeeds.
#[tauri::command]
pub fn notification_click_ack<R: Runtime>(webview: Webview<R>) -> Result<(), String> {
    main_only(webview.label(), ACK)?;
    acked(webview.app_handle(), front::<R>);
    Ok(())
}

fn failed(why: &dyn std::fmt::Display) -> String {
    format!("The notification could not be shown ({why}).")
}

/// Brings the main window to the front for a click.
fn front<R: Runtime>(app: &AppHandle<R>) {
    crate::screenshot_commands::bring_to_front(app, "a notification was clicked");
}

/// A click: the shell is told, and the focus waits for its ack (see the module's comment).
#[cfg(any(windows, test))]
fn clicked<R: Runtime>(app: &AppHandle<R>, tag: &str) {
    use tauri::Emitter;
    let click = NotificationClick {
        tag: tag.to_owned(),
    };
    if let Err(e) = app.emit_to(crate::MAIN, EVENT, click) {
        crate::say(
            app,
            &format!("telling the window of a notification's click: {e}"),
        );
    }
    await_ack(app, ACK_WAIT, front::<R>);
}

/// Makes a click pending, and calls `front` after `wait` unless an ack cleared it by then.
/// Without the managed [`PendingFocus`] there is nothing to wait on: `front` at once.
#[cfg(any(windows, test))]
fn await_ack<R, F>(app: &AppHandle<R>, wait: std::time::Duration, front: F)
where
    R: Runtime,
    F: FnOnce(&AppHandle<R>) + Send + 'static,
{
    let Some(pending) = app.try_state::<PendingFocus>() else {
        front(app);
        return;
    };
    let click = pending.start();
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(wait).await;
        if app
            .try_state::<PendingFocus>()
            .is_some_and(|pending| pending.take_click(click))
        {
            front(&app);
        }
    });
}

/// The ack: `front` if a click is pending, which it clears.
fn acked<R: Runtime>(app: &AppHandle<R>, front: impl FnOnce(&AppHandle<R>)) {
    if app
        .try_state::<PendingFocus>()
        .is_some_and(|pending| pending.take())
    {
        front(app);
    }
}

/// Whether the app runs from cargo's own `target/debug` or `target/release`: there the plugin
/// sends its notifications under PowerShell's AppUserModelID rather than the app's, which no
/// installer registered. The same rule here, so both kinds of notification name the same app.
/// (Papote's builds go to `papote-target`, and a dev build registers its own id: `flavour`.)
#[cfg(any(windows, test))]
fn in_cargo_target(exe_dir: &std::path::Path) -> bool {
    let mut parts = exe_dir.components().rev();
    let profile = parts.next().map(|c| c.as_os_str().to_owned());
    let target = parts.next().map(|c| c.as_os_str().to_owned());
    target.is_some_and(|t| t == "target") && profile.is_some_and(|p| p == "debug" || p == "release")
}

/// The toast as notify-rust builds the plugin's: the title, an empty second line, the body, no
/// sound, the short stay; plus the click.
#[cfg(windows)]
fn show<R: Runtime>(
    app: &AppHandle<R>,
    title: &str,
    body: Option<&str>,
    tag: String,
) -> Result<(), String> {
    use tauri_winrt_notification::{Duration, Toast};
    let exe = tauri::utils::platform::current_exe().map_err(|e| failed(&e))?;
    let app_id = if exe.parent().is_some_and(in_cargo_target) {
        Toast::POWERSHELL_APP_ID
    } else {
        app.config().identifier.as_str()
    };
    let handle = app.clone();
    Toast::new(app_id)
        .title(title)
        .text1("")
        .text2(body.unwrap_or_default())
        .sound(None)
        .duration(Duration::Short)
        // Any activation: the toast has no buttons, so it is a click on its body.
        .on_activated(move |_action| {
            clicked(&handle, &tag);
            Ok(())
        })
        .show()
        .map_err(|e| failed(&e))
}

/// Elsewhere than Windows: the plugin's own notification. Its desktop side reports no click, so
/// `tag` is unused and [`EVENT`] is never sent.
#[cfg(not(windows))]
fn show<R: Runtime>(
    app: &AppHandle<R>,
    title: &str,
    body: Option<&str>,
    _tag: String,
) -> Result<(), String> {
    use tauri_plugin_notification::NotificationExt;
    let mut note = app.notification().builder().title(title);
    if let Some(body) = body {
        note = note.body(body);
    }
    note.show().map_err(|e| failed(&e))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::MAIN;
    use crate::mock_ipc::{invoke, window};
    use serde_json::json;
    use std::path::Path;
    use std::sync::mpsc;
    use std::time::Duration;
    use tauri::Listener;
    use tauri::test::{mock_builder, mock_context, noop_assets};

    #[test]
    fn only_the_main_window_may_show_a_notification() {
        let app = mock_builder()
            .invoke_handler(tauri::generate_handler![notify_clickable])
            .build(mock_context(noop_assets()))
            .unwrap_or_else(|e| panic!("{e}"));
        let other = window(&app, "popup");
        let args = json!({ "title": "Done", "body": "The build passed.", "tag": "n_1" });
        assert_eq!(
            invoke(&other, "notify_clickable", args),
            Err(json!("Only Papote's main window may show a notification."))
        );
        // The arguments are checked before anything is shown: a tag is required, a body is not.
        let main = window(&app, MAIN);
        assert!(invoke(&main, "notify_clickable", json!({ "title": "Done" })).is_err());
        assert!(
            invoke(
                &other,
                "notify_clickable",
                json!({ "title": "Done", "tag": "n_1" })
            )
            .is_err()
        );
    }

    #[test]
    fn a_click_sends_the_main_window_the_tag() {
        let app = mock_builder()
            .manage(PendingFocus::default())
            .build(mock_context(noop_assets()))
            .unwrap_or_else(|e| panic!("{e}"));
        let main = window(&app, MAIN);
        let (tx, rx) = mpsc::channel();
        main.listen(EVENT, move |event| {
            let _ = tx.send(event.payload().to_owned());
        });
        clicked(app.handle(), "c_01ABC/m_7");
        let payload = rx
            .recv_timeout(Duration::from_secs(5))
            .unwrap_or_else(|e| panic!("no event: {e}"));
        assert_eq!(
            serde_json::from_str::<serde_json::Value>(&payload).ok(),
            Some(json!({ "tag": "c_01ABC/m_7" }))
        );
    }

    #[test]
    fn a_click_without_a_window_is_only_logged() {
        let app = mock_builder()
            .manage(PendingFocus::default())
            .build(mock_context(noop_assets()))
            .unwrap_or_else(|e| panic!("{e}"));
        clicked(app.handle(), "n_1");
    }

    /// An app holding the pending state, whose main window may call the ack.
    fn app_with_ack() -> tauri::App<tauri::test::MockRuntime> {
        mock_builder()
            .manage(PendingFocus::default())
            .invoke_handler(tauri::generate_handler![notification_click_ack])
            .build(mock_context(noop_assets()))
            .unwrap_or_else(|e| panic!("{e}"))
    }

    /// A `front` that says on `tx` it was called, with `name`.
    fn told(
        tx: &mpsc::Sender<&'static str>,
        name: &'static str,
    ) -> impl FnOnce(&AppHandle<tauri::test::MockRuntime>) + Send + 'static {
        let tx = tx.clone();
        move |_| {
            let _ = tx.send(name);
        }
    }

    const LONG: Duration = Duration::from_secs(60);
    const SHORT: Duration = Duration::from_millis(50);
    /// Longer than [`SHORT`], for a fallback that should not fire.
    const QUIET: Duration = Duration::from_millis(400);

    #[test]
    fn the_ack_brings_the_window_to_the_front_only_when_a_click_is_pending() {
        let app = app_with_ack();
        let (tx, rx) = mpsc::channel();
        acked(app.handle(), told(&tx, "ack"));
        assert!(rx.try_recv().is_err(), "nothing was pending");
        await_ack(app.handle(), LONG, told(&tx, "fallback"));
        acked(app.handle(), told(&tx, "ack"));
        assert_eq!(rx.try_recv().ok(), Some("ack"));
        // A repeat finds nothing pending.
        acked(app.handle(), told(&tx, "ack"));
        assert!(rx.try_recv().is_err(), "a repeat ack did nothing");
    }

    #[test]
    fn without_an_ack_the_fallback_brings_the_window_to_the_front() {
        let app = app_with_ack();
        let (tx, rx) = mpsc::channel();
        await_ack(app.handle(), SHORT, told(&tx, "fallback"));
        assert_eq!(
            rx.recv_timeout(Duration::from_secs(5)).ok(),
            Some("fallback")
        );
        // The fallback cleared the click: a late ack does nothing.
        acked(app.handle(), told(&tx, "ack"));
        assert!(rx.try_recv().is_err(), "a late ack did nothing");
    }

    #[test]
    fn an_ack_cancels_the_fallback() {
        let app = app_with_ack();
        let (tx, rx) = mpsc::channel();
        await_ack(app.handle(), SHORT, told(&tx, "fallback"));
        acked(app.handle(), told(&tx, "ack"));
        assert_eq!(rx.try_recv().ok(), Some("ack"));
        assert!(rx.recv_timeout(QUIET).is_err(), "the fallback did nothing");
    }

    #[test]
    fn an_older_clicks_fallback_leaves_a_newer_click_pending() {
        let app = app_with_ack();
        let (tx, rx) = mpsc::channel();
        await_ack(app.handle(), SHORT, told(&tx, "older"));
        await_ack(app.handle(), LONG, told(&tx, "newer"));
        assert!(
            rx.recv_timeout(QUIET).is_err(),
            "the older fallback did nothing"
        );
        acked(app.handle(), told(&tx, "ack"));
        assert_eq!(rx.try_recv().ok(), Some("ack"));
    }

    #[test]
    fn only_the_main_window_may_acknowledge_a_click() {
        let app = app_with_ack();
        let other = window(&app, "popup");
        assert_eq!(
            invoke(&other, "notification_click_ack", json!({})),
            Err(json!(
                "Only Papote's main window may acknowledge a notification's click."
            ))
        );
        // A refused ack leaves the click pending.
        await_ack(app.handle(), LONG, |_| {});
        let _ = invoke(&other, "notification_click_ack", json!({}));
        assert!(app.state::<PendingFocus>().take(), "still pending");
        // With nothing pending the main window's ack succeeds and does nothing.
        let main = window(&app, MAIN);
        assert_eq!(
            invoke(&main, "notification_click_ack", json!({})),
            Ok(json!(null))
        );
    }

    #[test]
    fn only_cargos_own_target_folders_count_as_uninstalled() {
        for dir in ["C:/code/app/target/debug", "/home/me/app/target/release"] {
            assert!(in_cargo_target(Path::new(dir)), "{dir}");
        }
        for dir in [
            "C:/projects/papote-target/debug",
            "C:/projects/papote-target/agent/debug",
            "C:/Users/me/AppData/Local/Papote",
            "C:/code/target/debug/deps",
            "debug",
            "",
        ] {
            assert!(!in_cargo_target(Path::new(dir)), "{dir}");
        }
    }
}
