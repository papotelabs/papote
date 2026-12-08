//! The pure side of [`crate::native_menu`]: the [`NativeMenu`] event the shell reads (its
//! TypeScript twin generated with ts-rs), which of the WebView's items are spelling ones and how
//! they are labelled, the one right-click held for the shell, and the commands its answer may
//! select. No WebView2 here, so all of it is tested on any system.

// Elsewhere than Windows nothing reads the WebView's menu: only the types and the tests are used.
#![cfg_attr(not(windows), allow(dead_code))]

use serde::Serialize;
use ts_rs::TS;

/// A right-click the WebView holds until the shell answers: the payload of the `native-menu`
/// event.
#[derive(Clone, Debug, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct NativeMenu {
    /// The right-click's id, which `native_menu_pick` answers. 0 for one that could not be
    /// held: there is nothing to answer.
    pub id: u32,
    /// Its spelling items, in the WebView's order; none when the word is spelled right.
    pub items: Vec<NativeItem>,
}

/// One spelling item: a suggestion, "Add to dictionary" and the like, as the WebView words it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct NativeItem {
    /// The WebView's id of the item: the `command` the shell answers when it is chosen.
    pub command: i32,
    /// The item's text, its access-key marks removed.
    pub label: String,
    /// Whether the WebView lets it be chosen now.
    pub enabled: bool,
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
