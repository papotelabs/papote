//! Safe mode: Papote starts with every plugin's interface changes off (page views, `ui`, their
//! style sheets and modules), so a power plugin that broke the window can be removed or fixed
//! in Settings › Plugins. Asked for by `--safe-mode` on the app's command line, by
//! `PAPOTE_SAFE_MODE=1`, or, on Windows, by Shift held when the app starts. The page learns it
//! from `window.__PAPOTE_SAFE_MODE__` ([`crate::init_scripts::SAFE_MODE_SCRIPT`]); the shell
//! also enters it when Shift is held on its boot screen.

use std::ffi::{OsStr, OsString};

/// The command-line flag.
pub const FLAG: &str = "--safe-mode";

/// The environment variable; `1` asks for safe mode.
pub const ENV: &str = "PAPOTE_SAFE_MODE";

/// Whether safe mode is asked for: `args` (the app's arguments, its program first) hold
/// [`FLAG`], `env` (the value of [`ENV`]) is `1`, or `shift_held`.
pub fn requested(
    args: impl IntoIterator<Item = OsString>,
    env: Option<&OsStr>,
    shift_held: bool,
) -> bool {
    shift_held || env == Some(OsStr::new("1")) || args.into_iter().skip(1).any(|a| a == FLAG)
}

/// Whether Shift is held now, as the app starts (Windows only; false elsewhere).
pub fn shift_held() -> bool {
    #[cfg(windows)]
    {
        use windows::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, VK_SHIFT};
        // SAFETY: reads the keyboard's state, nothing else; any key code is valid.
        #[allow(unsafe_code)] // reason: a Win32 call; no safe API reads a held key.
        let state = unsafe { GetAsyncKeyState(i32::from(VK_SHIFT.0)) };
        // The most significant bit: the key is down now.
        state < 0
    }
    #[cfg(not(windows))]
    {
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(list: &[&str]) -> Vec<OsString> {
        list.iter().map(OsString::from).collect()
    }

    #[test]
    fn the_flag_the_variable_or_shift_ask_for_it() {
        assert!(!requested(args(&["papote-app"]), None, false));
        assert!(requested(args(&["papote-app", "--safe-mode"]), None, false));
        assert!(requested(
            args(&["papote-app"]),
            Some(OsStr::new("1")),
            false
        ));
        assert!(requested(args(&["papote-app"]), None, true));
        // Only the exact flag, never the program's own name, and only `1`.
        assert!(!requested(args(&["--safe-mode"]), None, false));
        assert!(!requested(
            args(&["papote-app", "--safe-mode=no", "safe-mode"]),
            None,
            false
        ));
        assert!(!requested(
            args(&["papote-app"]),
            Some(OsStr::new("0")),
            false
        ));
        assert!(!requested(
            args(&["papote-app"]),
            Some(OsStr::new("")),
            false
        ));
    }
}
