//! Spelling suggestions for the shell's right-click menu, from the Windows spell checker.
//!
//! The shell draws every right-click menu itself (wiki: UI component guidelines, "Right-click
//! menus"). On a right-click in a text field it finds the word under the caret and asks
//! [`spell_check`] about it: the word is misspelled when no dictionary installed on this
//! computer knows it, the person's own language first, and then its suggestions come back. The
//! shell shows them first in its menu and replaces the word itself; "Add to dictionary" calls
//! [`spell_add`].
//!
//! The WebView2's own menu was read for this before, but it hands its spelling items over with
//! empty labels, so the words came from nowhere: the system's checker is asked instead.
//!
//! Elsewhere than Windows there is no checker: every word is taken as spelled right.

// Elsewhere than Windows only the commands and the pure helpers are used.
#![cfg_attr(not(windows), allow(dead_code))]

use crate::main_window::main_only;
use serde::Serialize;

/// What the refusal says the main window alone may do.
const ANSWER: &str = "check the spelling of its fields";

/// The longest word checked, in characters: anything longer is not a word.
pub const MAX_WORD: usize = 64;

/// The most suggestions given, as the WebView's own menu shows.
pub const MAX_SUGGESTIONS: usize = 5;

/// The answer about one word.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SpellCheck {
    /// No installed dictionary knows the word.
    pub misspelled: bool,
    /// What it may have meant, best first; none for a word spelled right.
    pub suggestions: Vec<String>,
}

/// Whether `word` is worth asking about: one word, not too long, with a letter in it.
pub fn checkable(word: &str) -> bool {
    let count = word.chars().count();
    count > 0
        && count <= MAX_WORD
        && !word.chars().any(char::is_whitespace)
        && word.chars().any(char::is_alphabetic)
}

/// The suggestions of each language, in order, joined: no repeat, never the word itself, at
/// most [`MAX_SUGGESTIONS`].
pub fn merge(word: &str, lists: Vec<Vec<String>>) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for s in lists.into_iter().flatten() {
        let s = s.trim().to_owned();
        if s.is_empty() || s == word || out.contains(&s) {
            continue;
        }
        out.push(s);
        if out.len() == MAX_SUGGESTIONS {
            break;
        }
    }
    out
}

/// Whether `word` is misspelled, and its suggestions.
#[tauri::command]
pub fn spell_check<R: tauri::Runtime>(
    webview: tauri::Webview<R>,
    word: String,
) -> Result<SpellCheck, String> {
    main_only(webview.label(), ANSWER)?;
    if !checkable(&word) {
        return Ok(SpellCheck::default());
    }
    #[cfg(windows)]
    {
        win::check(&word).map_err(|e| format!("The spelling could not be checked ({e})."))
    }
    #[cfg(not(windows))]
    Ok(SpellCheck::default())
}

/// Adds `word` to the person's dictionary, so it is no longer marked.
#[tauri::command]
pub fn spell_add<R: tauri::Runtime>(
    webview: tauri::Webview<R>,
    word: String,
) -> Result<(), String> {
    main_only(webview.label(), ANSWER)?;
    if !checkable(&word) {
        return Err("Only one word can be added to the dictionary.".to_owned());
    }
    #[cfg(windows)]
    {
        win::add(&word).map_err(|e| format!("The word could not be added to the dictionary ({e})."))
    }
    #[cfg(not(windows))]
    Ok(())
}

#[cfg(windows)]
#[allow(unsafe_code)] // reason: the Windows spell checker's COM calls.
mod win {
    use super::{SpellCheck, merge};
    use std::cell::RefCell;
    use windows::Win32::Globalization::{
        GetUserDefaultLocaleName, ISpellChecker, ISpellCheckerFactory, SpellCheckerFactory,
    };
    use windows::Win32::System::Com::{
        CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx,
        CoTaskMemFree, IEnumString,
    };
    use windows::core::{HSTRING, PWSTR, Result};

    /// The most dictionaries asked: the person's own languages, rarely more than a few.
    const MAX_LANGUAGES: usize = 16;

    // A command without `async` runs on the main thread: the checkers are made there once.
    thread_local! {
        static CHECKERS: RefCell<Option<Vec<ISpellChecker>>> = const { RefCell::new(None) };
    }

    /// One checker per installed dictionary, the person's own language first.
    fn checkers() -> Result<Vec<ISpellChecker>> {
        let cached = CHECKERS.with(|c| c.borrow().clone());
        if let Some(list) = cached {
            return Ok(list);
        }
        let list = make()?;
        CHECKERS.with(|c| *c.borrow_mut() = Some(list.clone()));
        Ok(list)
    }

    fn make() -> Result<Vec<ISpellChecker>> {
        // SAFETY: COM on this thread; already started (by the window) answers so, harmlessly.
        let _ = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
        // SAFETY: the system's spell checker factory, an in-process COM object.
        let factory: ISpellCheckerFactory =
            unsafe { CoCreateInstance(&SpellCheckerFactory, None, CLSCTX_INPROC_SERVER)? };
        let mut tags: Vec<String> = user_locale().into_iter().collect();
        // SAFETY: the factory's own list of installed dictionaries.
        if let Ok(list) = unsafe { factory.SupportedLanguages() } {
            for tag in strings(&list) {
                if !tags.iter().any(|t| t.eq_ignore_ascii_case(&tag)) {
                    tags.push(tag);
                }
            }
        }
        let mut out = Vec::new();
        for tag in tags.into_iter().take(MAX_LANGUAGES) {
            let tag = HSTRING::from(tag.as_str());
            // SAFETY: plain calls on the factory, with a language tag.
            let supported = unsafe { factory.IsSupported(&tag) }.is_ok_and(|b| b.as_bool());
            if supported && let Ok(checker) = unsafe { factory.CreateSpellChecker(&tag) } {
                out.push(checker);
            }
        }
        Ok(out)
    }

    /// The person's language, as a tag such as `fr-FR`.
    fn user_locale() -> Option<String> {
        let mut buf = [0u16; 85];
        // SAFETY: writes at most the buffer's length.
        let len = unsafe { GetUserDefaultLocaleName(&mut buf) };
        let len = usize::try_from(len).ok()?.checked_sub(1)?;
        Some(String::from_utf16_lossy(buf.get(..len)?))
    }

    /// The strings of a COM enumerator, each freed once read.
    fn strings(list: &IEnumString) -> Vec<String> {
        let mut out = Vec::new();
        while out.len() < 64 {
            let mut one = [PWSTR::null()];
            let mut fetched = 0u32;
            // SAFETY: one slot to fill, and the count fetched.
            let hr = unsafe { list.Next(&mut one, Some(&mut fetched as *mut u32)) };
            if hr.is_err() || fetched == 0 || one[0].is_null() {
                break;
            }
            // SAFETY: a string the enumerator allocated for us, read then freed.
            unsafe {
                if let Ok(s) = one[0].to_string() {
                    out.push(s);
                }
                CoTaskMemFree(Some(one[0].0 as *const _));
            }
        }
        out
    }

    /// Whether this checker marks `word`.
    fn marks(checker: &ISpellChecker, word: &HSTRING) -> Result<bool> {
        // SAFETY: checks the one word; an error found is the word marked.
        let errors = unsafe { checker.Check(word)? };
        let mut first = None;
        // SAFETY: one slot; S_FALSE and none in it when no error was found.
        let hr = unsafe { errors.Next(&mut first) };
        Ok(hr.is_ok() && first.is_some())
    }

    pub(super) fn check(word: &str) -> Result<SpellCheck> {
        let list = checkers()?;
        let h = HSTRING::from(word);
        let mut lists = Vec::new();
        for checker in &list {
            if !marks(checker, &h)? {
                // One dictionary knows it: spelled right.
                return Ok(SpellCheck::default());
            }
            // SAFETY: the checker's suggestions for the word.
            if let Ok(found) = unsafe { checker.Suggest(&h) } {
                lists.push(strings(&found));
            }
        }
        if list.is_empty() {
            return Ok(SpellCheck::default());
        }
        Ok(SpellCheck {
            misspelled: true,
            suggestions: merge(word, lists),
        })
    }

    pub(super) fn add(word: &str) -> Result<()> {
        let h = HSTRING::from(word);
        for checker in checkers()? {
            // SAFETY: adds the word to the person's dictionary of that language.
            unsafe { checker.Add(&h)? };
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::MAIN;

    #[test]
    fn only_one_word_with_a_letter_is_checked() {
        assert!(checkable("theire"));
        assert!(checkable("l'été"));
        assert!(!checkable(""));
        assert!(!checkable("two words"));
        assert!(!checkable("1234"));
        assert!(!checkable(&"a".repeat(MAX_WORD + 1)));
        assert!(checkable(&"a".repeat(MAX_WORD)));
    }

    #[test]
    fn suggestions_are_joined_without_repeats_or_the_word() {
        let lists = vec![
            vec!["their".into(), "there".into(), "theire".into()],
            vec![
                "there".into(),
                " ".into(),
                "theirs".into(),
                "thee".into(),
                "the".into(),
                "then".into(),
            ],
        ];
        assert_eq!(
            merge("theire", lists),
            ["their", "there", "theirs", "thee", "the"]
        );
    }

    /// Asks this computer's checker: needs an English dictionary, so run by hand
    /// (`cargo test -p papote-app system_checker -- --ignored --nocapture`).
    #[cfg(windows)]
    #[test]
    #[ignore = "needs the system's English dictionary"]
    fn the_system_checker_marks_a_misspelled_word() {
        let wrong = win::check("theire").unwrap_or_else(|e| panic!("{e}"));
        eprintln!("theire: {wrong:?}");
        assert!(wrong.misspelled);
        assert!(!wrong.suggestions.is_empty());
        let right = win::check("their").unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(right, SpellCheck::default());
    }

    #[test]
    fn the_commands_answer_the_main_window_only() {
        use crate::mock_ipc::{invoke, window};
        use serde_json::json;
        use tauri::test::{mock_builder, mock_context, noop_assets};
        let app = mock_builder()
            .invoke_handler(tauri::generate_handler![spell_check, spell_add])
            .build(mock_context(noop_assets()))
            .unwrap_or_else(|e| panic!("{e}"));
        let main = window(&app, MAIN);
        let other = window(&app, "popup");
        // Not a word: nothing asked of the system.
        assert_eq!(
            invoke(&main, "spell_check", json!({ "word": "two words" })),
            Ok(json!({ "misspelled": false, "suggestions": [] }))
        );
        assert!(invoke(&other, "spell_check", json!({ "word": "theire" })).is_err());
        assert!(invoke(&other, "spell_add", json!({ "word": "theire" })).is_err());
        assert!(invoke(&main, "spell_add", json!({ "word": "two words" })).is_err());
        assert!(invoke(&main, "spell_check", json!({ "word": 3 })).is_err());
    }
}
