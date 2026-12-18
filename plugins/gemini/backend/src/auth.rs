//! How the Gemini CLI signs in, from the files of `~/.gemini` it reads itself:
//! - `settings.json` (JSON with comments): the method chosen, `security.auth.selectedType`, or
//!   `selectedAuthType` as older versions wrote it (`oauth-personal`, `gemini-api-key`,
//!   `vertex-ai`, `cloud-shell`, `compute-default-credentials`);
//! - `oauth_creds.json`: a Google-account sign-in cached; only whether it is there, never read;
//! - `google_accounts.json`: the Google account signed in (`active`);
//! - `.env`: which of the variables the CLI reads it sets, by name; a value never leaves here.
//!
//! The person's environment is not seen (the component has none of it): the views say so.

use crate::jsonc;
use serde_json::{Value, json};

/// The variables of `.env` the CLI's sign-in reads, in the order they are listed.
pub const ENV_NAMES: [&str; 6] = [
    "GEMINI_API_KEY",
    "GOOGLE_API_KEY",
    "GOOGLE_CLOUD_PROJECT",
    "GOOGLE_CLOUD_LOCATION",
    "GOOGLE_GENAI_USE_VERTEXAI",
    "GOOGLE_GENAI_USE_GCA",
];

/// Switches: counted only when their value is `true`, as the CLI reads them.
const SWITCHES: [&str; 2] = ["GOOGLE_GENAI_USE_VERTEXAI", "GOOGLE_GENAI_USE_GCA"];

/// The longest method name kept; a longer or stranger one is not a method.
const MAX_METHOD: usize = 64;

/// The sign-in as `auth.read` answers it:
/// `{ settingsFile, selected, settingsProblem, googleSignIn, account, envFile }`, `envFile` the
/// names `.env` sets, or `null` when there is no `.env`.
pub fn read(
    settings: Option<&[u8]>,
    accounts: Option<&[u8]>,
    env: Option<&[u8]>,
    oauth_cached: bool,
) -> Value {
    let (selected, problem) = match settings.map(selected_method) {
        None => (None, None),
        Some(Ok(method)) => (method, None),
        Some(Err(why)) => (None, Some(why)),
    };
    json!({
        "settingsFile": settings.is_some(),
        "selected": selected,
        "settingsProblem": problem,
        "googleSignIn": oauth_cached,
        "account": accounts.and_then(active_account),
        "envFile": env.map(env_names),
    })
}

/// The method `settings.json` chose; `None` when it chose none.
pub fn selected_method(bytes: &[u8]) -> Result<Option<String>, String> {
    let text = std::str::from_utf8(bytes).map_err(|_| "settings.json is not UTF-8 text")?;
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    if text.trim().is_empty() {
        return Ok(None);
    }
    let settings: Value = serde_json::from_str(&jsonc::strip(text))
        .map_err(|e| format!("settings.json is not valid JSON ({e})"))?;
    let chosen = settings["security"]["auth"]["selectedType"]
        .as_str()
        .or_else(|| settings["selectedAuthType"].as_str());
    Ok(chosen
        .map(str::trim)
        .filter(|m| is_method(m))
        .map(str::to_owned))
}

fn is_method(m: &str) -> bool {
    !m.is_empty()
        && m.len() <= MAX_METHOD
        && m.chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
}

/// The account `google_accounts.json` says is signed in, when it looks like an address.
pub fn active_account(bytes: &[u8]) -> Option<String> {
    let accounts: Value = serde_json::from_slice(bytes).ok()?;
    let active = accounts["active"].as_str()?.trim();
    let plausible = active.len() <= 254
        && active.contains('@')
        && !active.chars().any(|c| c.is_whitespace() || c.is_control());
    plausible.then(|| active.to_owned())
}

/// The names of [`ENV_NAMES`] that `.env` sets to a value (a switch: to `true`), in that order.
/// The values are dropped here.
pub fn env_names(bytes: &[u8]) -> Vec<&'static str> {
    let text = String::from_utf8_lossy(bytes);
    let mut set: Vec<&'static str> = Vec::new();
    for line in text.lines() {
        let line = line.trim();
        let line = line.strip_prefix("export ").unwrap_or(line).trim_start();
        if line.starts_with('#') {
            continue;
        }
        let Some((key, value)) = line.split_once('=') else {
            continue;
        };
        let Some(name) = ENV_NAMES.iter().find(|n| **n == key.trim()) else {
            continue;
        };
        let value = unquoted(value.trim());
        let counts = if SWITCHES.contains(name) {
            value.eq_ignore_ascii_case("true")
        } else {
            !value.is_empty()
        };
        if counts && !set.contains(name) {
            set.push(name);
        } else if !counts {
            // A later line that empties it wins, as in the CLI's dotenv.
            set.retain(|n| n != name);
        }
    }
    ENV_NAMES
        .iter()
        .copied()
        .filter(|n| set.contains(n))
        .collect()
}

/// A value without its quotes, or without the comment after an unquoted value.
fn unquoted(value: &str) -> &str {
    for quote in ['"', '\''] {
        if let Some(rest) = value.strip_prefix(quote) {
            return rest.split(quote).next().unwrap_or("").trim();
        }
    }
    match value.find(" #") {
        Some(at) => value[..at].trim(),
        None if value.starts_with('#') => "",
        None => value,
    }
}
