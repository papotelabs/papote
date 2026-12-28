//! The scripts the main window runs before the page's own ([`scripts`]), main frame only, each
//! checking it is the top window itself: on Windows (and Android) WebView2 injects even "main
//! frame only" scripts into sub-frames, and a plugin's frame (a render frame, a `ui-frame`) must
//! get none of them.
//!
//! - [`FREEZE_SCRIPT`] freezes `Object.prototype` and `JSON`, and pins `Date`'s and `Array`'s `toJSON`.
//! - [`SAFE_MODE_SCRIPT`], in safe mode only ([`crate::safe_mode`]), tells the shell to leave
//!   every plugin's interface changes off.
//! - The launch seam ([`LaunchKey::init_script`]): `window.__PAPOTE_LAUNCH__`, which the shell's
//!   `launch.ts` takes and deletes before any plugin code runs. It calls `launch` with this
//!   start's key, kept in its closure only; the command refuses a call without it
//!   ([`LaunchKey::check`]), so page code that finds no seam cannot ask for the token. The same
//!   object carries the commands that change where the app connects (`remoteBackendSet`,
//!   `remoteBackendClear`, `remoteBackendRestart`), which ask for the key too.

use crate::token::{LaunchToken, RandomFailed};

/// Freezes `Object.prototype` in the main frame, before any of the page's own scripts run: what
/// Tauri's `freezePrototype` did, but for the main frame only. Tauri's own setting (off in
/// `tauri.conf.json`) reaches every frame, and a plugin's render frame (`frame_protocol`) must
/// not be frozen: Mermaid assigns properties an object inherits from it (wiki: Diagrams plugin).
///
/// It also freezes `JSON` and pins `window.JSON`, so a plugin's page view or `ui` module running
/// in the main frame cannot swap the functions the shell's wire path encodes and decodes with;
/// and it pins the `toJSON` that `JSON.stringify` would call on the wire's values, even the one
/// taken at boot: `Date.prototype.toJSON` stays the browser's own, `Array.prototype.toJSON` is
/// defined as nothing (as it was), both non-writable and non-configurable. A plain object's comes
/// from the frozen `Object.prototype`; a string, number or boolean of the wire is a primitive,
/// whose `toJSON` is never asked. The other built-in prototypes stay unfrozen: a library
/// assigning a property it inherits from one (as xterm did with `Object.prototype`) would then throw.
pub const FREEZE_SCRIPT: &str = "if (window.top === window) { Object.freeze(Object.prototype); \
Object.freeze(JSON); Object.defineProperty(window, \"JSON\", \
{ value: JSON, writable: false, configurable: false }); \
Object.defineProperty(Date.prototype, \"toJSON\", \
{ value: Date.prototype.toJSON, writable: false, configurable: false }); \
Object.defineProperty(Array.prototype, \"toJSON\", \
{ value: undefined, writable: false, configurable: false }); }";

/// Defines `window.__PAPOTE_SAFE_MODE__ = true`, non-writable and non-configurable, so no page
/// code can turn safe mode off once the app started in it.
pub const SAFE_MODE_SCRIPT: &str = r#"if (window.top === window) Object.defineProperty(window, "__PAPOTE_SAFE_MODE__", {
  value: true,
  writable: false,
  configurable: false,
  enumerable: false,
});"#;

/// What `launch` answers a call without this start's key.
pub const WRONG_KEY: &str =
    "Only Papote's own start-up may ask for the backend: the launch key is missing or wrong.";

/// The key `launch` asks of its caller: made at app start from the OS random generator, given
/// to the page only inside the launch seam's closure ([`LaunchKey::init_script`]). Kept in
/// Tauri's state.
pub struct LaunchKey(LaunchToken);

impl LaunchKey {
    /// A fresh key: 64 lowercase hex characters, as a token is.
    pub fn generate() -> Result<Self, RandomFailed> {
        LaunchToken::generate().map(Self)
    }

    /// The key's text, for a test that calls the commands as the seam does.
    #[cfg(test)]
    pub fn expose(&self) -> &str {
        self.0.expose()
    }

    /// `Ok` when `given` is this key, compared in constant time so the time taken says nothing
    /// of how close a guess was; else [`WRONG_KEY`].
    pub fn check(&self, given: Option<&str>) -> Result<(), String> {
        let expected = self.0.expose().as_bytes();
        let given = given.unwrap_or_default().as_bytes();
        let same = expected.len() == given.len()
            && expected
                .iter()
                .zip(given)
                .fold(0u8, |acc, (a, b)| acc | (a ^ b))
                == 0;
        if same {
            Ok(())
        } else {
            Err(WRONG_KEY.to_owned())
        }
    }

    /// The launch seam: `window.__PAPOTE_LAUNCH__`, non-writable but configurable so the shell
    /// can delete it once taken, calling `launch` with this key. The key lives in the closure
    /// only, and Tauri's `invoke` is taken when the script runs, before the page's code could
    /// swap it; the seam falls back to the one on `window` only if there was none yet.
    pub fn init_script(&self) -> String {
        format!(
            r#"if (window.top === window) (() => {{
  const key = "{key}";
  const internals = window.__TAURI_INTERNALS__;
  const invoke = internals && internals.invoke;
  const call = (cmd, args) => invoke
    ? invoke.call(internals, cmd, args)
    : window.__TAURI_INTERNALS__.invoke(cmd, args);
  const seam = (retry) => call("launch", {{ key, retry: retry === true }});
  seam.remoteBackendSet = (address, accessKey) =>
    call("remote_backend_set", {{ launchKey: key, address, key: accessKey == null ? null : accessKey }});
  seam.remoteBackendClear = () => call("remote_backend_clear", {{ launchKey: key }});
  seam.remoteBackendRestart = () => call("remote_backend_restart", {{ launchKey: key }});
  Object.freeze(seam);
  Object.defineProperty(window, "__PAPOTE_LAUNCH__", {{
    value: seam,
    writable: false,
    configurable: true,
    enumerable: false,
  }});
}})();"#,
            // Hex only: nothing to escape in a JavaScript string.
            key = self.0.expose()
        )
    }
}

/// The main window's initialization scripts, in order: the freeze first, then the safe-mode
/// flag when `safe_mode`, then the launch seam with `key`.
pub fn scripts(safe_mode: bool, key: &LaunchKey) -> Vec<String> {
    let mut out = vec![FREEZE_SCRIPT.to_owned()];
    if safe_mode {
        out.push(SAFE_MODE_SCRIPT.to_owned());
    }
    out.push(key.init_script());
    out
}

#[cfg(test)]
#[path = "init_scripts_tests.rs"]
mod tests;
