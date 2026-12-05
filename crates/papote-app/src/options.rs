//! The sidecar's command line.
//!
//! The token is not here: it goes through stdin (process lists show arguments). The API key is
//! not here either: the sidecar inherits `ANTHROPIC_API_KEY` from the app's environment. The
//! sidecar detects the providers and chooses the default itself (Settings › Providers &
//! models); the app passes `--provider` only to forward a `PAPOTE_PROVIDER` force.

use papote_core::provider_pick::{BadProvider, Picked, forced};
use std::ffi::OsString;
use std::path::Path;

/// The provider `PAPOTE_PROVIDER` forces, if any. One that names none of the three is refused
/// before anything starts (the app quits saying so).
pub fn provider_force(papote_provider: Option<&str>) -> Result<Option<Picked>, BadProvider> {
    forced(papote_provider)
}

/// The sidecar's arguments. `forced` is the provider `PAPOTE_PROVIDER` names, passed on as
/// `--provider`. `dev_origin` is the dev server's origin, allowed beside the Tauri ones; the
/// caller passes it only in a debug build loading the dev server, never in a release build
/// (where the server refuses the flag anyway). `dev_loop` adds `--dev-loop`; the caller sets
/// it only in a debug build started by its dev script ([`crate::dev_loop`]), and a release
/// server refuses it too. No argument carries a secret.
pub fn sidecar_args(
    data_dir: &Path,
    forced: Option<Picked>,
    dev_origin: Option<&str>,
    dev_loop: bool,
) -> Vec<OsString> {
    let mut args: Vec<OsString> = vec![
        "--data-dir".into(),
        data_dir.as_os_str().to_owned(),
        "--exit-on-stdin-close".into(),
    ];
    if let Some(provider) = forced {
        args.push("--provider".into());
        args.push(provider.id().into());
    }
    if let Some(origin) = dev_origin {
        args.push("--allow-origin".into());
        args.push(origin.into());
    }
    if dev_loop {
        args.push("--dev-loop".into());
    }
    args
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_bad_provider_name_is_refused_before_the_start() {
        assert!(provider_force(Some("openai")).is_err());
        assert_eq!(provider_force(Some("")), Ok(None));
        assert_eq!(provider_force(None), Ok(None));
        for ok in ["demo", "claude-code", "anthropic"] {
            assert_eq!(provider_force(Some(ok)), Ok(Picked::parse(ok)), "{ok}");
        }
    }

    #[test]
    fn the_provider_is_passed_only_when_forced_and_no_secret_ever() {
        let plain = sidecar_args(Path::new("data"), None, None, false);
        assert_eq!(
            plain,
            ["--data-dir", "data", "--exit-on-stdin-close"].map(OsString::from)
        );
        let forced = sidecar_args(
            Path::new("data"),
            Some(Picked::ClaudeCode),
            Some("http://127.0.0.1:1420"),
            false,
        );
        assert_eq!(
            forced[3..],
            [
                "--provider",
                "claude-code",
                "--allow-origin",
                "http://127.0.0.1:1420"
            ]
            .map(OsString::from)
        );
        let dev = sidecar_args(Path::new("data"), None, None, true);
        assert_eq!(dev.last(), Some(&OsString::from("--dev-loop")));
    }
}
