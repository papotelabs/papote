//! The spelling items of the WebView's own right-click menu, offered in the shell's menu.
//!
//! The shell draws every right-click menu itself (wiki: UI component guidelines, "Right-click
//! menus"), but only the WebView knows a misspelled word's suggestions. On Windows the shell
//! lets a right-click in a field through when [`native_menu_ready`] said this hook is in place;
//! the WebView2 then raises `ContextMenuRequested`, which this module answers: its own menu is
//! not shown (`Handled`), the event is held (a deferral), and its spelling items go to the shell
//! as the [`EVENT`] event, `{ id, items: [{ command, label, enabled }] }` (no items when the word
//! is spelled right). The shell opens its menu with them first and answers with
//! [`native_menu_pick`]: the command chosen, which the WebView2 runs (it replaces the word or adds
//! it to the dictionary), or none. A request the shell never answers is let go when the next
//! one comes.
//!
//! In a debug build, Shift+right-click still gives the WebView's own menu, for Inspect, as the
//! shell's listener does. Elsewhere than Windows nothing is hooked: the shell never lets a
//! right-click through, and its menu has no spelling items.

// Elsewhere than Windows only the commands are used: they answer that there is no hook.
#![cfg_attr(not(windows), allow(dead_code))]

use serde::Serialize;
use std::sync::atomic::{AtomicBool, Ordering};

use crate::MAIN;

/// The event that brings a held right-click's spelling items to the shell.
pub const EVENT: &str = "native-menu";

/// A right-click the WebView holds until the shell answers.
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct NativeMenu {
    pub id: u32,
    pub items: Vec<NativeItem>,
}

/// One spelling item: a suggestion, "Add to dictionary" and the like, as the WebView words it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct NativeItem {
    pub command: i32,
    pub label: String,
    pub enabled: bool,
}

/// Whether the hook is in place, so the shell may let a right-click through.
#[derive(Default)]
pub struct Ready(AtomicBool);

impl Ready {
    fn set(&self) {
        self.0.store(true, Ordering::Release);
    }
}

/// Whether a right-click in a field may reach the WebView: true once the hook is in place.
#[tauri::command]
pub fn native_menu_ready<R: tauri::Runtime>(
    webview: tauri::Webview<R>,
    ready: tauri::State<'_, Ready>,
) -> bool {
    main_only(webview.label()).is_ok() && ready.0.load(Ordering::Acquire)
}

/// Refuses a caller other than the main window: only it shows the shell's menus.
fn main_only(label: &str) -> Result<(), String> {
    if label == MAIN {
        Ok(())
    } else {
        Err("Only Papote's main window may answer its right-click menu.".into())
    }
}

/// The shell's answer to the held right-click `id`: the command chosen, or none.
#[tauri::command]
pub fn native_menu_pick<R: tauri::Runtime>(
    webview: tauri::Webview<R>,
    id: u32,
    command: Option<i32>,
) -> Result<(), String> {
    main_only(webview.label())?;
    #[cfg(windows)]
    tauri::Manager::app_handle(&webview)
        .run_on_main_thread(move || win::pick(id, command))
        .map_err(|e| format!("The right-click menu's answer could not be given ({e})."))?;
    #[cfg(not(windows))]
    let _ = (id, command);
    Ok(())
}

/// Whether an item of the WebView's menu is a spelling one. WebView2 names every spelling item
/// (suggestions, "Add to dictionary") `spellCheck`; "Add to dictionary" is matched by name too,
/// should a runtime name it apart. Submenus (the spell-check languages) are left out.
pub fn is_spelling(name: &str, is_command: bool) -> bool {
    is_command
        && (name.eq_ignore_ascii_case("spellCheck")
            || name.to_ascii_lowercase().contains("dictionary"))
}

/// A label without its access-key marks: `&Add to dictionary` is "Add to dictionary", `&&` an `&`.
pub fn plain_label(label: &str) -> String {
    let mut out = String::with_capacity(label.len());
    let mut chars = label.chars();
    while let Some(c) = chars.next() {
        if c != '&' {
            out.push(c);
        } else if let Some(next) = chars.next() {
            out.push(next);
        }
    }
    out
}

/// The right-click held for the shell, of any kind `T`: only one, the last, under an id that
/// is never 0 (the id of a right-click that could not be held).
pub struct Holder<T> {
    held: Option<(u32, T)>,
    next: u32,
}

impl<T> Default for Holder<T> {
    fn default() -> Self {
        Self {
            held: None,
            next: 1,
        }
    }
}

impl<T> Holder<T> {
    /// Holds `item` under a new id; answers the id and the one held before, left unanswered
    /// (the page reloaded, say), for the caller to let go.
    pub fn hold(&mut self, item: T) -> (u32, Option<T>) {
        let id = self.next;
        self.next = id.wrapping_add(1).max(1);
        let older = self.held.replace((id, item)).map(|(_, older)| older);
        (id, older)
    }

    /// The item held under `id`; none for another id (a right-click already let go), which
    /// leaves the held one in place.
    pub fn take(&mut self, id: u32) -> Option<T> {
        if self.held.as_ref().is_some_and(|(held, _)| *held == id) {
            self.held.take().map(|(_, item)| item)
        } else {
            None
        }
    }
}

/// The command the WebView2 may run for the shell's answer: `command` only when it is one of
/// the `offered` spelling items' ids. The answer comes from the page's script, so another id
/// (Paste, Save as, Print, Inspect) is refused rather than handed to `SetSelectedCommandId`.
pub fn allowed_command(offered: &[i32], command: Option<i32>) -> Option<i32> {
    command.filter(|c| offered.contains(c))
}

/// One item of the WebView's menu, as a spelling item when it is one: `name` and
/// `is_command` decide, and only then is `read` asked for its label, command and state.
pub fn spelling_item<E>(
    name: &str,
    is_command: bool,
    read: impl FnOnce() -> Result<(String, i32, bool), E>,
) -> Result<Option<NativeItem>, E> {
    if !is_spelling(name, is_command) {
        return Ok(None);
    }
    let (label, command, enabled) = read()?;
    Ok(Some(NativeItem {
        command,
        label: plain_label(&label),
        enabled,
    }))
}

/// Puts the hook on the main window's WebView2; the shell is told it may use it once it is.
#[cfg(windows)]
#[allow(unsafe_code)] // reason: WebView2 COM calls; tauri lends its controller and no more.
pub fn install(window: &tauri::WebviewWindow) -> tauri::Result<()> {
    use tauri::Manager;
    let app = window.app_handle().clone();
    window.with_webview(move |webview| {
        // SAFETY: on the main thread, with the window's own live WebView2 controller.
        match unsafe { win::register(&app, &webview) } {
            Ok(()) => app.state::<Ready>().set(),
            Err(e) => eprintln!("papote-app: the spelling suggestions' hook failed: {e}"),
        }
    })
}

#[cfg(not(windows))]
pub fn install(_window: &tauri::WebviewWindow) -> tauri::Result<()> {
    Ok(())
}

#[cfg(windows)]
#[allow(unsafe_code)] // reason: WebView2 COM calls and the key state, on the main thread.
mod win {
    use super::{EVENT, Holder, NativeItem, NativeMenu, allowed_command, spelling_item};
    use crate::MAIN;
    use std::cell::RefCell;
    use tauri::Emitter;
    use webview2_com::Microsoft::Web::WebView2::Win32::{
        COREWEBVIEW2_CONTEXT_MENU_ITEM_KIND, COREWEBVIEW2_CONTEXT_MENU_ITEM_KIND_COMMAND,
        ICoreWebView2_11, ICoreWebView2ContextMenuItemCollection,
        ICoreWebView2ContextMenuRequestedEventArgs, ICoreWebView2Deferral,
    };
    use webview2_com::{ContextMenuRequestedEventHandler, take_pwstr};
    use windows_core_61::{Interface, PWSTR};

    /// A right-click held for the shell.
    struct Held {
        args: ICoreWebView2ContextMenuRequestedEventArgs,
        deferral: ICoreWebView2Deferral,
        /// The command ids of the spelling items sent to the shell: the only ones its answer
        /// may select.
        offered: Vec<i32>,
    }

    // The WebView2's objects live on the main thread: so does this.
    thread_local! {
        static HELD: RefCell<Holder<Held>> = RefCell::default();
    }

    pub(super) unsafe fn register(
        app: &tauri::AppHandle,
        webview: &tauri::webview::PlatformWebview,
    ) -> windows_core_61::Result<()> {
        let core = unsafe { webview.controller().CoreWebView2()? }.cast::<ICoreWebView2_11>()?;
        let app = app.clone();
        let handler = ContextMenuRequestedEventHandler::create(Box::new(move |_, args| {
            if let Some(args) = args {
                requested(&app, args);
            }
            Ok(())
        }));
        let mut token = Default::default();
        unsafe { core.add_ContextMenuRequested(&handler, &mut token) }
    }

    /// Debug builds: Shift held, the WebView's own menu shows (Inspect).
    fn wants_native() -> bool {
        use windows::Win32::UI::Input::KeyboardAndMouse::{GetKeyState, VK_SHIFT};
        // SAFETY: reads the calling thread's key state, nothing else.
        cfg!(debug_assertions) && unsafe { GetKeyState(i32::from(VK_SHIFT.0)) } < 0
    }

    fn requested(app: &tauri::AppHandle, args: ICoreWebView2ContextMenuRequestedEventArgs) {
        if wants_native() {
            return;
        }
        // SAFETY: the event's own arguments, on the main thread that raised it.
        let held = unsafe {
            let _ = args.SetHandled(true);
            args.GetDeferral()
        };
        let items = unsafe { args.MenuItems() }.and_then(|list| unsafe { spelling(&list) });
        let items = items.unwrap_or_else(|e| {
            eprintln!("papote-app: the right-click menu's items could not be read: {e}");
            Vec::new()
        });
        let Ok(deferral) = held else {
            // Not held: the WebView already went on, with no menu; the shell opens its own.
            let _ = app.emit_to(
                MAIN,
                EVENT,
                NativeMenu {
                    id: 0,
                    items: Vec::new(),
                },
            );
            return;
        };
        let offered = items.iter().map(|item| item.command).collect();
        let held = Held {
            args,
            deferral,
            offered,
        };
        let (id, older) = HELD.with(|h| h.borrow_mut().hold(held));
        // One left unanswered (the page reloaded, say) is let go.
        if let Some(older) = older {
            finish(older, None);
        }
        if app.emit_to(MAIN, EVENT, NativeMenu { id, items }).is_err() {
            pick(id, None);
        }
    }

    unsafe fn spelling(
        list: &ICoreWebView2ContextMenuItemCollection,
    ) -> windows_core_61::Result<Vec<NativeItem>> {
        let mut count = 0u32;
        unsafe { list.Count(&mut count)? };
        let mut out = Vec::new();
        for i in 0..count {
            let item = unsafe { list.GetValueAtIndex(i)? };
            let mut name = PWSTR::null();
            let mut kind = COREWEBVIEW2_CONTEXT_MENU_ITEM_KIND::default();
            unsafe {
                item.Name(&mut name)?;
                item.Kind(&mut kind)?;
            }
            let name = take_pwstr(name);
            let read = || -> windows_core_61::Result<(String, i32, bool)> {
                let mut label = PWSTR::null();
                let mut command = 0i32;
                // A BOOL, named by its type only: it moved between crates across windows-rs
                // versions.
                let mut enabled = Default::default();
                // SAFETY: the menu's own item, on the main thread that raised the event.
                unsafe {
                    item.Label(&mut label)?;
                    item.CommandId(&mut command)?;
                    item.IsEnabled(&mut enabled)?;
                }
                Ok((take_pwstr(label), command, enabled.as_bool()))
            };
            let is_command = kind == COREWEBVIEW2_CONTEXT_MENU_ITEM_KIND_COMMAND;
            out.extend(spelling_item(&name, is_command, read)?);
        }
        Ok(out)
    }

    /// The shell's answer to `id`; one for another right-click (already let go) is ignored.
    pub(super) fn pick(id: u32, command: Option<i32>) {
        if let Some(held) = HELD.with(|h| h.borrow_mut().take(id)) {
            finish(held, command);
        }
    }

    fn finish(held: Held, command: Option<i32>) {
        // SAFETY: the held event's own arguments and deferral, on the main thread.
        unsafe {
            if let Some(command) = allowed_command(&held.offered, command) {
                let _ = held.args.SetSelectedCommandId(command);
            }
            if let Err(e) = held.deferral.Complete() {
                eprintln!("papote-app: the right-click menu could not be let go: {e}");
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn spelling_items_are_the_commands_named_spellcheck_or_dictionary() {
        assert!(is_spelling("spellCheck", true));
        assert!(is_spelling("addToDictionary", true));
        assert!(!is_spelling("spellCheck", false), "the languages submenu");
        assert!(!is_spelling("paste", true));
        assert!(!is_spelling("emoji", true));
    }

    #[test]
    fn labels_lose_their_access_keys() {
        assert_eq!(plain_label("&Add to dictionary"), "Add to dictionary");
        assert_eq!(plain_label("uncommitted"), "uncommitted");
        assert_eq!(plain_label("R&&D"), "R&D");
        assert_eq!(plain_label("end&"), "end");
        assert_eq!(plain_label(""), "");
        assert_eq!(plain_label("&&&&"), "&&");
        assert_eq!(plain_label("é&ü"), "éü");
    }

    #[test]
    fn only_the_main_window_may_answer() {
        assert_eq!(main_only(MAIN), Ok(()));
        for other in ["", "main ", "MAIN", "settings", "plugin:evil"] {
            assert!(main_only(other).is_err(), "{other:?}");
        }
    }

    #[test]
    fn one_right_click_is_held_the_last_and_an_older_one_is_handed_back() {
        let mut holder = Holder::default();
        let (first, older) = holder.hold("a");
        assert_eq!((first, older), (1, None));
        let (second, older) = holder.hold("b");
        assert_eq!((second, older), (2, Some("a")), "the older one is let go");
        assert_eq!(holder.take(first), None, "its answer comes too late");
        assert_eq!(holder.take(0), None);
        assert_eq!(holder.take(second), Some("b"));
        assert_eq!(holder.take(second), None, "answered once");
    }

    #[test]
    fn only_an_offered_command_may_be_selected() {
        let offered = [7, 9];
        assert_eq!(allowed_command(&offered, Some(7)), Some(7));
        assert_eq!(allowed_command(&offered, Some(9)), Some(9));
        // Paste, Save as, Print, Inspect: ids the shell was never offered.
        for other in [0, 8, 26000, -1, i32::MAX] {
            assert_eq!(allowed_command(&offered, Some(other)), None, "{other}");
        }
        assert_eq!(allowed_command(&offered, None), None);
        assert_eq!(allowed_command(&[], Some(7)), None, "no spelling items");
    }

    #[test]
    fn ids_wrap_past_zero_which_is_never_given() {
        let mut holder = Holder {
            held: None,
            next: u32::MAX,
        };
        assert_eq!(holder.hold(()).0, u32::MAX);
        assert_eq!(holder.hold(()).0, 1, "0 means a right-click not held");
    }

    #[test]
    fn only_spelling_items_are_read_and_their_labels_made_plain() {
        let never = || -> Result<(String, i32, bool), String> { panic!("not a spelling item") };
        assert_eq!(spelling_item("paste", true, never), Ok(None));
        assert_eq!(spelling_item("spellCheck", false, never), Ok(None));
        let item = spelling_item("spellCheck", true, || {
            Ok::<_, String>(("&Hello".into(), 7, true))
        });
        assert_eq!(
            item,
            Ok(Some(NativeItem {
                command: 7,
                label: "Hello".into(),
                enabled: true,
            }))
        );
        let failed = spelling_item("addToDictionary", true, || Err("gone".to_owned()));
        assert_eq!(failed, Err("gone".to_owned()));
    }

    #[test]
    fn the_commands_answer_the_main_window_only() {
        use crate::mock_ipc::{invoke, window};
        use serde_json::json;
        use tauri::test::{mock_builder, mock_context, noop_assets};
        let app = mock_builder()
            .manage(Ready::default())
            .invoke_handler(tauri::generate_handler![
                native_menu_ready,
                native_menu_pick
            ])
            .build(mock_context(noop_assets()))
            .unwrap_or_else(|e| panic!("{e}"));
        let main = window(&app, MAIN);
        let other = window(&app, "popup");
        assert_eq!(
            invoke(&main, "native_menu_ready", json!({})),
            Ok(json!(false))
        );
        tauri::Manager::state::<Ready>(&app).set();
        assert_eq!(
            invoke(&main, "native_menu_ready", json!({})),
            Ok(json!(true))
        );
        assert_eq!(
            invoke(&other, "native_menu_ready", json!({})),
            Ok(json!(false))
        );
        // An answer to a right-click never held, or with no command, changes nothing.
        for args in [
            json!({ "id": 7, "command": 3 }),
            json!({ "id": 0, "command": null }),
        ] {
            assert_eq!(
                invoke(&main, "native_menu_pick", args.clone()),
                Ok(json!(null)),
                "{args}"
            );
            assert!(invoke(&other, "native_menu_pick", args).is_err());
        }
        assert!(invoke(&main, "native_menu_pick", json!({ "id": -1 })).is_err());
        assert!(invoke(&main, "native_menu_pick", json!({ "id": "1" })).is_err());
    }

    #[test]
    fn the_event_is_camel_case_json() {
        let menu = NativeMenu {
            id: 3,
            items: vec![NativeItem {
                command: 1,
                label: "x".into(),
                enabled: false,
            }],
        };
        assert_eq!(
            serde_json::to_value(&menu).ok(),
            Some(
                serde_json::json!({ "id": 3, "items": [{ "command": 1, "label": "x", "enabled": false }] })
            )
        );
    }
}
