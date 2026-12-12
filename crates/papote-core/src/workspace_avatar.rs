//! A workspace's own avatar ([`crate::conversation::Workspace::avatar`]), chosen in
//! Settings › This workspace: a tangram figure in a colouring, a figure of the person's own
//! made in the shell's editor, or a small image. Without one the shell derives the face from
//! the slug, as it always did.
//!
//! The figures and colourings are the shell's (`shell/src/ui/brand/avatarFace.ts`),
//! Papote's own square in its app icon's colouring among them (chosen only, never derived
//! from a slug). An image is checked
//! here, without IO: valid base64, magic bytes that match its type, at most
//! [`MAX_AVATAR_IMAGE_BYTES`] decoded. SVG and GIF are refused by having no variant.

use base64::Engine as _;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

/// Largest decoded avatar image, in bytes: 256 KiB. The shell downscales to 256×256 before
/// sending, so a real one is far below it; the cap keeps a workspace record (sent whole on
/// `workspaces`) small.
pub const MAX_AVATAR_IMAGE_BYTES: usize = 256 * 1024;

/// A workspace's chosen avatar. `kind` tags it on the wire.
// Not `Eq`: a custom figure's places are `f64`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(tag = "kind", rename_all = "camelCase")]
#[ts(export)]
pub enum WorkspaceAvatar {
    /// A tangram figure in a colouring, as the derived face but picked.
    Figure {
        /// The figure.
        figure: AvatarFigure,
        /// Its colouring.
        colouring: AvatarColouring,
    },
    /// A figure the person arranged in the shell's editor: the seven pieces placed as the
    /// built-in figures are, checked by [`WorkspaceAvatar::validate`].
    Custom {
        /// Its colouring.
        colouring: AvatarColouring,
        /// Exactly [`AVATAR_PIECES`] places, in the shell's piece order L1, L2, M, S1, S2,
        /// Q, P (`shell/src/ui/brand/tangramFigures.ts`).
        // A `Vec`, not `[AvatarPlace; 7]`: a wrong count then gets `validate`'s clear message
        // rather than a serde error.
        places: Vec<AvatarPlace>,
    },
    /// An image the person picked, at most [`MAX_AVATAR_IMAGE_BYTES`] decoded.
    Image {
        /// Its type; the magic bytes of `data` match it.
        mime: AvatarImageMime,
        /// The image, standard base64 with padding (not a `data:` URL).
        data: String,
    },
}

/// How many pieces a tangram has, so how many places a custom figure lists.
pub const AVATAR_PIECES: usize = 7;

/// The index of the parallelogram in a custom figure's places: the only piece whose mirror
/// image differs from it turned, so the only one that may be `mirrored`.
pub const AVATAR_PARALLELOGRAM: usize = 6;

/// The range a custom place's `x` and `y` must fall in: the built-in figures' 13×13 frame
/// plus a margin of 1, so a piece may stick out a little but not wander off.
pub const AVATAR_PLACE_RANGE: (f64, f64) = (-1.0, 14.0);

/// One piece of a custom figure, placed as the shell draws a piece: drawn at the origin in
/// units where the whole square is 8×8, then `translate(x y) rotate(angle)`, and for the
/// parallelogram alone `scale(-1, 1)` first when `mirrored`.
///
/// Invariants once [`WorkspaceAvatar::validate`] accepts it: `x` and `y` finite within
/// [`AVATAR_PLACE_RANGE`]; `angle` in degrees, a multiple of 45 in (-180, 180].
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[ts(export)]
pub struct AvatarPlace {
    /// Where the piece's origin goes, across.
    pub x: f64,
    /// Where the piece's origin goes, down.
    pub y: f64,
    /// Its turn, in degrees clockwise (SVG's `rotate`).
    pub angle: f64,
    /// Whether it is flipped; only the parallelogram may be.
    pub mirrored: bool,
}

/// The tangram figures a workspace may wear, Papote's own `square` (the app icon) among them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum AvatarFigure {
    /// A cat.
    Cat,
    /// A duck.
    Duck,
    /// An arrow.
    Arrow,
    /// A fish.
    Fish,
    /// A heart.
    Heart,
    /// A swan.
    Swan,
    /// A house.
    House,
    /// A fox.
    Fox,
    /// Papote's square, the app icon's figure.
    Square,
}

/// The colourings a figure may take.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum AvatarColouring {
    /// Fig.
    Fig,
    /// Lagoon.
    Lagoon,
    /// Sage.
    Sage,
    /// Iris.
    Iris,
    /// Honey.
    Honey,
    /// Papote's, as the app icon: cream pair and tangerine pieces on a dark tile.
    Papote,
}

/// The image types an avatar may be: raster formats a webview shows without a script.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub enum AvatarImageMime {
    /// PNG.
    #[serde(rename = "image/png")]
    Png,
    /// JPEG.
    #[serde(rename = "image/jpeg")]
    Jpeg,
    /// WebP.
    #[serde(rename = "image/webp")]
    Webp,
}

impl AvatarImageMime {
    /// Its wire name, for messages.
    fn name(self) -> &'static str {
        match self {
            Self::Png => "image/png",
            Self::Jpeg => "image/jpeg",
            Self::Webp => "image/webp",
        }
    }

    /// Whether `bytes` start as a file of this type does.
    fn matches(self, bytes: &[u8]) -> bool {
        match self {
            Self::Png => bytes.starts_with(b"\x89PNG\r\n\x1a\n"),
            Self::Jpeg => bytes.starts_with(&[0xFF, 0xD8, 0xFF]),
            Self::Webp => bytes.len() >= 12 && &bytes[..4] == b"RIFF" && &bytes[8..12] == b"WEBP",
        }
    }
}

impl WorkspaceAvatar {
    /// Checks an avatar before it is saved; the message says what is wrong, for the person.
    /// A figure is valid by its type; a custom figure must place its seven pieces in the frame
    /// at multiples of 45°; an image must decode, match its type and fit the cap.
    pub fn validate(&self) -> Result<(), String> {
        match self {
            Self::Figure { .. } => Ok(()),
            Self::Custom { places, .. } => validate_places(places),
            Self::Image { mime, data } => validate_image(*mime, data),
        }
    }
}

/// Checks a custom figure's places; the first fault found is the message.
fn validate_places(places: &[AvatarPlace]) -> Result<(), String> {
    if places.len() != AVATAR_PIECES {
        return Err(format!(
            "avatar.places must hold exactly {AVATAR_PIECES} places (L1, L2, M, S1, S2, Q, P), not {}",
            places.len()
        ));
    }
    places
        .iter()
        .enumerate()
        .try_for_each(|(i, place)| check_place(i, place))
}

/// Checks place `i` of a custom figure: in the frame, turned by a multiple of 45° in
/// (-180, 180], and mirrored only when it is the parallelogram.
fn check_place(i: usize, place: &AvatarPlace) -> Result<(), String> {
    let (low, high) = AVATAR_PLACE_RANGE;
    for (name, value) in [("x", place.x), ("y", place.y)] {
        if !(value.is_finite() && (low..=high).contains(&value)) {
            return Err(format!(
                "avatar.places[{i}].{name} must be a number from {low} to {high}"
            ));
        }
    }
    let angle = place.angle;
    if !angle.is_finite() || angle % 45.0 != 0.0 {
        return Err(format!("avatar.places[{i}].angle must be a multiple of 45"));
    }
    if angle <= -180.0 || angle > 180.0 {
        return Err(format!(
            "avatar.places[{i}].angle must be above -180 and at most 180"
        ));
    }
    if place.mirrored && i != AVATAR_PARALLELOGRAM {
        return Err(format!(
            "avatar.places[{i}].mirrored may be true only on the parallelogram, places[{AVATAR_PARALLELOGRAM}]"
        ));
    }
    Ok(())
}

/// Checks an image: plain base64 that decodes within the cap to bytes of its type.
fn validate_image(mime: AvatarImageMime, data: &str) -> Result<(), String> {
    // Refuse a huge string before decoding it: base64 is 4 characters per 3 bytes.
    if data.len() > MAX_AVATAR_IMAGE_BYTES.div_ceil(3) * 4 {
        return Err(too_large());
    }
    if data.starts_with("data:") {
        return Err("avatar.data must be plain base64, not a data: URL".into());
    }
    let bytes = base64::engine::general_purpose::STANDARD
        .decode(data)
        .map_err(|_| "avatar.data is not valid base64".to_owned())?;
    if bytes.len() > MAX_AVATAR_IMAGE_BYTES {
        return Err(too_large());
    }
    if !mime.matches(&bytes) {
        return Err(format!("avatar.data is not {} data", mime.name()));
    }
    Ok(())
}

/// The message for an image over [`MAX_AVATAR_IMAGE_BYTES`].
fn too_large() -> String {
    format!(
        "avatar image is larger than {} KiB",
        MAX_AVATAR_IMAGE_BYTES / 1024
    )
}

#[cfg(test)]
#[path = "workspace_avatar_tests.rs"]
mod tests;
