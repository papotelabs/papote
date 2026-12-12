//! A plugin's `mark`: its tile drawn by the shell in Papote's tangram style with the theme's
//! colours, from flat polygons in a 16×16 box (wiki: Plugin manifest). Read leniently, as the
//! store page keys are: a mark that breaks a rule is dropped with a warning, never refusing the
//! plugin. Inside a mark an unknown key is a fault too (the manifest is strict about keys).

use crate::workspace_avatar::AvatarColouring;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use ts_rs::TS;

/// The most pieces a mark may hold.
pub const MARK_MAX_PIECES: usize = 12;
/// The fewest and most points of a piece.
pub const MARK_POINTS: (usize, usize) = (3, 16);
/// The side of the box the points are drawn in.
pub const MARK_BOX: f64 = 16.0;

/// A plugin's mark: a colouring and 1 to [`MARK_MAX_PIECES`] pieces, drawn in order.
// Not `Eq`: points are `f64`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[ts(export)]
pub struct PluginMark {
    /// One of Papote's avatar colourings.
    pub colouring: AvatarColouring,
    /// The polygons, in a 16×16 box, drawn in this order.
    pub pieces: Vec<MarkPiece>,
}

/// One flat polygon of a mark.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[ts(export)]
pub struct MarkPiece {
    /// Which colour of the colouring it takes.
    pub tone: MarkTone,
    /// 3 to 16 `[x, y]` points, each finite within 0..=16.
    pub points: Vec<[f64; 2]>,
}

/// The colour of a piece, taken from the mark's colouring and the theme.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum MarkTone {
    /// The colouring's dark pieces.
    Ink,
    /// Its tangerine-ish pieces.
    Accent,
    /// The tile colour, to cut a hole.
    Ground,
}

/// Reads a manifest's `mark` value. `Err` says what is wrong, for a warning.
pub fn read(value: Value) -> Result<PluginMark, String> {
    let mark: PluginMark = serde_json::from_value(value).map_err(|e| e.to_string())?;
    if mark.pieces.is_empty() || mark.pieces.len() > MARK_MAX_PIECES {
        return Err(format!(
            "pieces must hold 1 to {MARK_MAX_PIECES} pieces, not {}",
            mark.pieces.len()
        ));
    }
    let (min, max) = MARK_POINTS;
    for (i, piece) in mark.pieces.iter().enumerate() {
        if !(min..=max).contains(&piece.points.len()) {
            return Err(format!(
                "pieces[{i}].points must hold {min} to {max} points, not {}",
                piece.points.len()
            ));
        }
        for (j, point) in piece.points.iter().enumerate() {
            if point
                .iter()
                .any(|v| !(v.is_finite() && (0.0..=MARK_BOX).contains(v)))
            {
                return Err(format!(
                    "pieces[{i}].points[{j}] must be [x, y] numbers from 0 to {MARK_BOX}"
                ));
            }
        }
    }
    Ok(mark)
}
