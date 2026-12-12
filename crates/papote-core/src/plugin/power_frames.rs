//! The `ui-frame` side of a power plugin's manifest (wiki: Plugin sandbox › Power plugins): the
//! `frames` map of origins and the features each may allow, checked against `permissions.embed`.

use super::permissions::check_origin;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use ts_rs::TS;

/// What a plugin's views may let a `ui-frame` of `origin` use: a key of the manifest's `frames`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[ts(export)]
pub struct FrameEntry {
    /// The permission policy features (`fullscreen`, `clipboard-write`) the frame may be
    /// allowed: those of [`FRAME_FEATURES`], and for a power plugin those of
    /// [`POWER_FRAME_FEATURES`] too.
    #[serde(default)]
    pub allow: Vec<String>,
}

/// The `ui-frame` features any plugin may allow.
pub const FRAME_FEATURES: [&str; 7] = [
    "fullscreen",
    "clipboard-read",
    "clipboard-write",
    "picture-in-picture",
    "autoplay",
    "encrypted-media",
    "web-share",
];

/// The `ui-frame` features only a power plugin may allow: they reach the person's devices,
/// where they are, or their screen.
pub const POWER_FRAME_FEATURES: [&str; 11] = [
    "camera",
    "microphone",
    "geolocation",
    "display-capture",
    "midi",
    "usb",
    "serial",
    "hid",
    "bluetooth",
    "screen-wake-lock",
    "xr-spatial-tracking",
];

/// Checks `frames`: each key an origin, each feature known; for a plugin that is not a power
/// plugin, each origin granted by `permissions.embed` and only the features of
/// [`FRAME_FEATURES`].
pub(super) fn check_frames(
    frames: &BTreeMap<String, FrameEntry>,
    embed: &[String],
    power: bool,
) -> Result<(), String> {
    for (origin, entry) in frames {
        check_origin(origin).map_err(|_| {
            format!("frames: {origin:?} must be an origin like https://grafana.example.com")
        })?;
        if !power && !embed.iter().any(|e| embed_covers(e, origin)) {
            return Err(format!(
                "frames: {origin:?} is not granted by permissions.embed"
            ));
        }
        for feature in &entry.allow {
            let basic = FRAME_FEATURES.contains(&feature.as_str());
            if !basic && !POWER_FRAME_FEATURES.contains(&feature.as_str()) {
                return Err(format!(
                    "frames: {origin:?}: {feature:?} is not a known feature"
                ));
            }
            if !basic && !power {
                return Err(format!(
                    "frames: {origin:?}: {feature:?} needs a power plugin"
                ));
            }
        }
    }
    Ok(())
}

/// Whether the `permissions.embed` entry `entry` grants `origin`, as the shell matches them:
/// the same origin, or `entry` ending in `:*` and `origin` on the same scheme and host, with
/// any port or none.
pub fn embed_covers(entry: &str, origin: &str) -> bool {
    if entry == origin {
        return true;
    }
    let Some(base) = entry.strip_suffix(":*") else {
        return false;
    };
    match origin.strip_prefix(base) {
        Some("") => true,
        Some(rest) => rest
            .strip_prefix(':')
            .is_some_and(|port| port == "*" || port.parse::<u16>().is_ok()),
        None => false,
    }
}
