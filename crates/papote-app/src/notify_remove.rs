//! Taking notifications back out of the system's notification centre once the person dealt with
//! them: `notification_remove`, and the Windows toast `notify_clickable` shows, with the group and
//! tag that make it removable.
//!
//! `tauri-winrt-notification` sets no tag or group on a toast (only a progress toast gets one), so
//! the toast is built here through the `windows` crate, the same way (same XML, same silent
//! short toast, the click handler of `notify_click`) with [`GROUP`] and [`windows_tag`] added.
//! Removal names the same group, tag and app id. Elsewhere than Windows the plugin's own
//! notification is shown and nothing is removed.

use crate::main_window::main_only;
use tauri::{Manager, Runtime, Webview};

/// What the refusal says the main window alone may do.
const REMOVE: &str = "remove notifications";

/// The group of every toast Papote shows (Windows keys a toast by app, group and tag).
#[cfg(any(windows, test))]
const GROUP: &str = "papote";

/// The longest tag Windows takes, in UTF-16 units.
#[cfg(any(windows, test))]
const MAX_TAG_UNITS: usize = 64;

/// The Windows tag of the shell's `tag`: the tag itself when it fits [`MAX_TAG_UNITS`], else `h`
/// and 16 hex digits of its FNV-1a hash. Showing and removing both use it, so they agree.
#[cfg(any(windows, test))]
pub(crate) fn windows_tag(tag: &str) -> String {
    if tag.encode_utf16().count() <= MAX_TAG_UNITS {
        return tag.to_owned();
    }
    let hash = tag.bytes().fold(0xcbf2_9ce4_8422_2325_u64, |hash, byte| {
        (hash ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3)
    });
    format!("h{hash:016x}")
}

/// Takes the notifications the shell gave these `tags` to `notify_clickable` out of the system's
/// notification centre (Windows only; elsewhere it does nothing). A tag with no notification is
/// not an error. Answers once the system did it, or why it did not.
#[tauri::command]
pub async fn notification_remove<R: Runtime>(
    webview: Webview<R>,
    tags: Vec<String>,
) -> Result<(), String> {
    main_only(webview.label(), REMOVE)?;
    if tags.is_empty() {
        return Ok(());
    }
    let app = webview.app_handle().clone();
    // The system's call blocks: off the async threads.
    tauri::async_runtime::spawn_blocking(move || remove(&app, &tags))
        .await
        .map_err(|e| format!("The notifications could not be removed ({e})."))?
}

#[cfg(not(windows))]
fn remove<R: Runtime>(_app: &tauri::AppHandle<R>, _tags: &[String]) -> Result<(), String> {
    Ok(())
}

#[cfg(windows)]
fn remove<R: Runtime>(app: &tauri::AppHandle<R>, tags: &[String]) -> Result<(), String> {
    remove_tags(&app_id(app)?, tags)
}

/// Takes the toasts shown under `app_id` with these shell `tags` out of the notification centre.
#[cfg(windows)]
fn remove_tags(app_id: &str, tags: &[String]) -> Result<(), String> {
    use windows::{UI::Notifications::ToastNotificationManager, core::HSTRING};
    let app_id = HSTRING::from(app_id);
    let group = HSTRING::from(GROUP);
    let history = ToastNotificationManager::History().map_err(|e| failed(&e))?;
    let mut first_error = None;
    for tag in tags {
        // A tag with no toast (already gone, never shown) is not an error to Windows either.
        if let Err(e) =
            history.RemoveGroupedTagWithId(&HSTRING::from(windows_tag(tag)), &group, &app_id)
        {
            first_error.get_or_insert_with(|| failed(&e));
        }
    }
    first_error.map_or(Ok(()), Err)
}

#[cfg(windows)]
fn failed(why: &dyn std::fmt::Display) -> String {
    format!("The notifications could not be removed ({why}).")
}

/// The AppUserModelID the toasts are sent under: whether the app runs from cargo's own target
/// folder (then PowerShell's, which no installer registered) decides, as the plugin does.
#[cfg(windows)]
pub(crate) fn app_id<R: Runtime>(app: &tauri::AppHandle<R>) -> Result<String, String> {
    let exe = tauri::utils::platform::current_exe()
        .map_err(|e| format!("The notification could not be shown ({e})."))?;
    Ok(
        if exe
            .parent()
            .is_some_and(crate::notify_click::in_cargo_target)
        {
            tauri_winrt_notification::Toast::POWERSHELL_APP_ID.to_owned()
        } else {
            app.config().identifier.clone()
        },
    )
}

/// `text` as XML text or attribute content.
#[cfg(any(windows, test))]
fn escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '&' => out.push_str("&amp;"),
            '\'' => out.push_str("&apos;"),
            '"' => out.push_str("&quot;"),
            c => out.push(c),
        }
    }
    out
}

/// The toast's XML: the title, an empty second line, the body, no sound, the short stay.
#[cfg(any(windows, test))]
fn toast_xml(title: &str, body: &str) -> String {
    format!(
        r#"<toast duration="short"><visual><binding template="ToastGeneric"><text id="1">{}</text><text id="2"></text><text id="3">{}</text></binding></visual><audio silent="true" /></toast>"#,
        escape(title),
        escape(body)
    )
}

/// Shows a toast under `app_id` with [`GROUP`] and `tag`'s [`windows_tag`], calling `on_click`
/// for any activation (the toast has no buttons: a click on its body). A toast shown again with
/// the same tag replaces the older one.
#[cfg(windows)]
pub(crate) fn show_toast(
    app_id: &str,
    title: &str,
    body: &str,
    tag: &str,
    on_click: impl Fn() + Send + 'static,
) -> windows::core::Result<()> {
    use windows::{
        Data::Xml::Dom::XmlDocument,
        Foundation::TypedEventHandler,
        UI::Notifications::{ToastNotification, ToastNotificationManager},
        core::HSTRING,
    };
    let xml = XmlDocument::new()?;
    xml.LoadXml(&HSTRING::from(toast_xml(title, body)))?;
    let toast = ToastNotification::CreateToastNotification(&xml)?;
    toast.SetTag(&HSTRING::from(windows_tag(tag)))?;
    toast.SetGroup(&HSTRING::from(GROUP))?;
    toast.Activated(&TypedEventHandler::new(move |_, _| {
        on_click();
        Ok(())
    }))?;
    ToastNotificationManager::CreateToastNotifierWithId(&HSTRING::from(app_id))?.Show(&toast)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::MAIN;
    use crate::mock_ipc::{invoke, window};
    use serde_json::json;
    use tauri::test::{mock_builder, mock_context, noop_assets};

    #[test]
    fn a_short_tag_is_left_as_it_is() {
        for tag in ["n_1", "c_01ABC/m_7", &"a".repeat(64)] {
            assert_eq!(windows_tag(tag), tag);
        }
    }

    #[test]
    fn a_long_tag_becomes_a_stable_short_one() {
        let long = format!("c_01ABC/{}", "m".repeat(80));
        let short = windows_tag(&long);
        assert_eq!(short, windows_tag(&long), "stable");
        assert!(short.encode_utf16().count() <= MAX_TAG_UNITS, "{short}");
        assert_ne!(short, long);
        let other = format!("c_01ABD/{}", "m".repeat(80));
        assert_ne!(short, windows_tag(&other));
        // Counted in UTF-16 units: 33 astral characters are 66 units.
        let astral = "😀".repeat(33);
        assert!(windows_tag(&astral).encode_utf16().count() <= MAX_TAG_UNITS);
        assert_ne!(windows_tag(&astral), astral);
    }

    #[test]
    fn the_toast_text_is_escaped() {
        let xml = toast_xml("a <b> & \"c\"", "it's");
        assert!(xml.contains("a &lt;b&gt; &amp; &quot;c&quot;"), "{xml}");
        assert!(xml.contains("it&apos;s"), "{xml}");
    }

    #[test]
    fn only_the_main_window_may_remove_notifications() {
        let app = mock_builder()
            .invoke_handler(tauri::generate_handler![notification_remove])
            .build(mock_context(noop_assets()))
            .unwrap_or_else(|e| panic!("{e}"));
        let other = window(&app, "popup");
        let refused = Err(json!("Only Papote's main window may remove notifications."));
        assert_eq!(
            invoke(&other, "notification_remove", json!({ "tags": ["n_1"] })),
            refused
        );
        let main = window(&app, MAIN);
        // Nothing to remove: answered at once, whatever the system.
        assert_eq!(
            invoke(&main, "notification_remove", json!({ "tags": [] })),
            Ok(json!(null))
        );
        // Not refused (what the system answers for a tag nobody showed is its business).
        assert_ne!(
            invoke(
                &main,
                "notification_remove",
                json!({ "tags": ["n_1", "c_01ABC/m_7"] })
            ),
            refused
        );
        // The list is required.
        assert!(invoke(&main, "notification_remove", json!({})).is_err());
    }

    /// The toasts of `app_id` in the notification centre, as (tag, group).
    #[cfg(windows)]
    fn in_centre(app_id: &str) -> Vec<(String, String)> {
        use windows::{UI::Notifications::ToastNotificationManager, core::HSTRING};
        let history = ToastNotificationManager::History().unwrap_or_else(|e| panic!("{e}"));
        let toasts = history
            .GetHistoryWithId(&HSTRING::from(app_id))
            .unwrap_or_else(|e| panic!("{e}"));
        toasts
            .into_iter()
            .map(|t| {
                let tag = t.Tag().map(|s| s.to_string()).unwrap_or_default();
                let group = t.Group().map(|s| s.to_string()).unwrap_or_default();
                (tag, group)
            })
            .collect()
    }

    /// Waits up to 5 s for the notification centre to hold (or not) `key`.
    #[cfg(windows)]
    fn centre_holds(app_id: &str, key: &(String, String), held: bool) -> bool {
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
        loop {
            if in_centre(app_id).contains(key) == held {
                return true;
            }
            if std::time::Instant::now() > deadline {
                return false;
            }
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
    }

    /// Shows a real toast: run by hand (`cargo test -p papote-app -- --ignored centre`).
    #[cfg(windows)]
    #[test]
    #[ignore = "shows a real toast in Windows' notification centre"]
    fn a_shown_toast_leaves_the_notification_centre_once_removed() {
        let app_id = tauri_winrt_notification::Toast::POWERSHELL_APP_ID;
        // A short tag and one past Windows' limit (hashed), as the shell's entry ids may be.
        for tag in [
            "n_papote_test".to_owned(),
            format!("c_test/{}", "m".repeat(80)),
        ] {
            show_toast(app_id, "Papote test", "Removed in a moment.", &tag, || {})
                .unwrap_or_else(|e| panic!("{e}"));
            let key = (windows_tag(&tag), GROUP.to_owned());
            assert!(
                centre_holds(app_id, &key, true),
                "shown: {:?}",
                in_centre(app_id)
            );
            remove_tags(app_id, std::slice::from_ref(&tag)).unwrap_or_else(|e| panic!("{e}"));
            assert!(
                centre_holds(app_id, &key, false),
                "removed: {:?}",
                in_centre(app_id)
            );
        }
    }
}
