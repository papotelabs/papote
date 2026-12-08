//! Says out loud that Papote could not start. A release build has no console
//! (`windows_subsystem = "windows"`), so an error `main` returns would go nowhere: the person
//! opens Papote and nothing happens. A native message box says it instead; it needs no Tauri app,
//! which is what failed to build. The same text is in `papote.log` when the log could be opened
//! (`main`'s setup writes it there first).

/// The sentence the person reads, from the error's chain.
pub(crate) fn message(error: &anyhow::Error) -> String {
    let chain = format!("{error:#}");
    let stop = if chain.ends_with('.') { "" } else { "." };
    format!(
        "Papote could not start: {chain}{stop}\n\nPapote's log (papote.log, in its logs folder) \
         may say more."
    )
}

/// Writes `error` to stderr and, in a release build on Windows, shows it in a message box,
/// waiting until the person closes it. A debug build has its console, and its dev script must
/// not hang on a box.
pub(crate) fn show(error: &anyhow::Error) {
    let text = message(error);
    eprintln!("papote-app: {text}");
    #[cfg(all(windows, not(debug_assertions)))]
    message_box(&text);
}

#[cfg(all(windows, not(debug_assertions)))]
#[allow(unsafe_code)] // reason: one Win32 call; there is no Tauri app to show a dialog with.
fn message_box(text: &str) {
    use windows::Win32::UI::WindowsAndMessaging::{MB_ICONERROR, MB_OK, MessageBoxW};
    use windows::core::HSTRING;
    let (text, title) = (HSTRING::from(text), HSTRING::from("Papote"));
    // SAFETY: both strings live across the call, which only reads them; no owner window.
    unsafe { MessageBoxW(None, &text, &title, MB_OK | MB_ICONERROR) };
}

#[cfg(test)]
mod tests {
    use super::*;
    use anyhow::Context;

    #[test]
    fn the_message_gives_the_whole_chain() {
        let error = Err::<(), _>(anyhow::anyhow!("PAPOTE_PROVIDER names no provider"))
            .context("error encountered during setup hook")
            .unwrap_err();
        let text = message(&error);
        assert!(
            text.starts_with(
                "Papote could not start: error encountered during setup hook: \
                 PAPOTE_PROVIDER names no provider."
            ),
            "{text}"
        );
        assert!(text.contains("papote.log"));
        let ended = message(&anyhow::anyhow!("The log folder could not be found."));
        assert!(
            ended.starts_with("Papote could not start: The log folder could not be found.\n"),
            "{ended}"
        );
    }
}
