//! How the main window was left, so it opens the same way next time.
//!
//! `window.json` in the app's data folder says whether the window was maximised and holds its
//! normal rectangle: the one it has when not maximised, which is the restore rectangle while it
//! is. [`opening`] turns that into how to open the window now. A missing file, or one that
//! cannot be read, opens it as a first start does ([`Opening::FIRST`]: maximised), so a damaged
//! file never stops Papote from starting; a rectangle on no screen connected now keeps its size
//! and is centred.
//!
//! Pixels are physical, as the system reports them: `x` and `y` are the top-left corner of the
//! window with its frame, `width` and `height` the size inside the frame (tauri's inner size).
//!
//! This module has no window in it: [`crate::window_keeper`] reads the window and saves.

use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

/// The file's name, in the app's data folder.
const FILE_NAME: &str = "window.json";

/// The size inside the frame a first start asks for, in logical pixels.
pub const DEFAULT_SIZE: (f64, f64) = (1280.0, 800.0);

/// The smallest size inside the frame the window takes, in logical pixels.
pub const MIN_SIZE: (f64, f64) = (720.0, 480.0);

/// The longest side a rectangle may have: beyond any screen, so a file saying more is damaged.
const MAX_SIDE: u32 = 100_000;

/// How far from the origin a corner may be, for the same reason.
const MAX_OFFSET: u32 = 1_000_000;

/// How much of the title bar's length must be on a screen for the window to be reachable
/// there, in logical pixels; also how far above the screen's bottom the bar must start.
const GRAB: f64 = 96.0;

/// How far above a screen's top the window's top may be and its title bar still be caught, in
/// logical pixels.
const SLACK: f64 = 16.0;

/// The window's rectangle when it is not maximised, in physical pixels.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct NormalRect {
    /// The left edge of the window with its frame.
    pub x: i32,
    /// The top edge of the window with its frame.
    pub y: i32,
    /// The width inside the frame.
    pub width: u32,
    /// The height inside the frame.
    pub height: u32,
}

impl NormalRect {
    /// The rectangle, unless no window has it (an empty one, or numbers beyond any screen).
    pub fn new(x: i32, y: i32, width: u32, height: u32) -> Option<Self> {
        let plausible = (1..=MAX_SIDE).contains(&width)
            && (1..=MAX_SIDE).contains(&height)
            && x.unsigned_abs() <= MAX_OFFSET
            && y.unsigned_abs() <= MAX_OFFSET;
        plausible.then_some(Self {
            x,
            y,
            width,
            height,
        })
    }
}

/// What the file holds. `maximized` is required, so `{}` is a damaged file, not a window left
/// unmaximised; unknown fields are ignored (a newer Papote may have written them).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct WindowMemory {
    /// Whether the window was maximised (or would be once un-minimised).
    pub maximized: bool,
    /// Its normal rectangle; none when it was never seen unmaximised.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub normal: Option<NormalRect>,
}

/// What a look at the window tells: whether it is maximised, and its normal rectangle when
/// that can be told now (elsewhere than on Windows, only while it is not maximised).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Seen {
    /// Whether the window is maximised.
    pub maximized: bool,
    /// The normal rectangle, when known.
    pub normal: Option<NormalRect>,
}

impl WindowMemory {
    /// What to remember after `seen`: a look that could not tell the normal rectangle keeps
    /// the one known before, so maximising never loses the size to restore to.
    pub fn after(before: Option<WindowMemory>, seen: Seen) -> Self {
        Self {
            maximized: seen.maximized,
            normal: seen.normal.or(before.and_then(|b| b.normal)),
        }
    }
}

/// The work area of a screen (what the taskbar leaves) in physical pixels, and its scale.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Screen {
    /// The work area's left edge.
    pub x: i32,
    /// The work area's top edge.
    pub y: i32,
    /// The work area's width.
    pub width: u32,
    /// The work area's height.
    pub height: u32,
    /// Physical pixels per logical pixel.
    pub scale: f64,
}

impl Screen {
    /// The scale, or 1 when the system gave none that can divide.
    fn scale(&self) -> f64 {
        if self.scale.is_finite() && self.scale > 0.0 {
            self.scale
        } else {
            1.0
        }
    }

    /// How much of `rect` is on this screen, in square pixels; none when its title bar could
    /// not be caught here (too little of its length on the screen, or above or below it).
    fn shows(&self, rect: &NormalRect) -> Option<i64> {
        let scale = self.scale();
        let grab = (GRAB * scale).round() as i64;
        let slack = (SLACK * scale).round() as i64;
        let (left, top) = (i64::from(self.x), i64::from(self.y));
        let (right, bottom) = (left + i64::from(self.width), top + i64::from(self.height));
        let (x, y) = (i64::from(rect.x), i64::from(rect.y));
        let across = (x + i64::from(rect.width)).min(right) - x.max(left);
        let down = (y + i64::from(rect.height)).min(bottom) - y.max(top);
        let caught = across >= grab && down > 0 && y >= top - slack && y <= bottom - grab;
        caught.then_some(across * down)
    }
}

/// Where the window opens.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Place {
    /// Where the system puts a new window (a first start).
    System,
    /// In the middle of the primary screen: the remembered place is on no screen now.
    Centered,
    /// At the remembered place.
    At {
        /// The top-left corner in logical pixels of its screen, as the window builder takes it.
        logical: (f64, f64),
        /// The rectangle asked for, in physical pixels: the remembered one, its size fitted.
        /// What the builder makes of logical pixels may be a little off, which
        /// [`crate::window_keeper::settle`] corrects. Read on Windows only, where it is known
        /// how; elsewhere the builder's place stands.
        #[cfg_attr(
            not(windows),
            allow(dead_code, reason = "read by window_keeper::settle on Windows only")
        )]
        exact: NormalRect,
    },
}

/// How to open the window: sizes in logical pixels, as the window builder takes them.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Opening {
    /// Open maximised; the size and place are then what un-maximising goes back to.
    pub maximized: bool,
    /// The width inside the frame.
    pub width: f64,
    /// The height inside the frame.
    pub height: f64,
    /// Where.
    pub place: Place,
}

impl Opening {
    /// A first start, and any start whose file is missing or damaged: maximised, restoring to
    /// the default size where the system puts it.
    pub const FIRST: Opening = Opening {
        maximized: true,
        width: DEFAULT_SIZE.0,
        height: DEFAULT_SIZE.1,
        place: Place::System,
    };
}

/// How to open the window given what was remembered and the screens connected now (`primary`
/// is the one a centred window goes to).
///
/// The remembered place is kept when the title bar can be caught on a screen; otherwise the
/// window is centred. The size is never under [`MIN_SIZE`], nor over the work area of the
/// screen it opens on (a smaller screen than last time).
pub fn opening(
    memory: Option<WindowMemory>,
    screens: &[Screen],
    primary: Option<Screen>,
) -> Opening {
    let Some(memory) = memory else {
        return Opening::FIRST;
    };
    let Some(normal) = memory.normal else {
        return Opening {
            maximized: memory.maximized,
            ..Opening::FIRST
        };
    };
    let on = screens
        .iter()
        .filter_map(|screen| Some((screen.shows(&normal)?, screen)))
        .max_by_key(|(area, _)| *area)
        .map(|(_, screen)| *screen);
    let screen = on.or(primary);
    let scale = screen.map_or(1.0, |s| s.scale());
    let (most_wide, most_high) = screen.map_or((f64::INFINITY, f64::INFINITY), |s| {
        (f64::from(s.width) / scale, f64::from(s.height) / scale)
    });
    let width = fit(f64::from(normal.width) / scale, MIN_SIZE.0, most_wide);
    let height = fit(f64::from(normal.height) / scale, MIN_SIZE.1, most_high);
    let place = match on {
        Some(_) => Place::At {
            logical: (f64::from(normal.x) / scale, f64::from(normal.y) / scale),
            exact: NormalRect {
                // Rounded as the window builder rounds them; the casts cannot wrap (they
                // saturate), and a fitted size is no larger than a screen.
                width: (width * scale).round() as u32,
                height: (height * scale).round() as u32,
                ..normal
            },
        },
        None => Place::Centered,
    };
    Opening {
        maximized: memory.maximized,
        width,
        height,
        place,
    }
}

/// `side` no longer than `most` and no shorter than `least`, which wins when they disagree (a
/// screen smaller than the smallest window).
fn fit(side: f64, least: f64, most: f64) -> f64 {
    side.min(most).max(least)
}

/// The file's path in `data_dir`.
pub fn path_in(data_dir: &Path) -> PathBuf {
    data_dir.join(FILE_NAME)
}

/// Reads the file's text. Fails with a sentence when it is not valid JSON, lacks `maximized`,
/// or holds a rectangle no window has.
pub fn parse(text: &str) -> Result<WindowMemory, String> {
    // A file saved by a Windows editor may start with a byte order mark.
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let memory: WindowMemory =
        serde_json::from_str(text).map_err(|e| format!("{FILE_NAME} could not be read: {e}"))?;
    if let Some(n) = memory.normal
        && NormalRect::new(n.x, n.y, n.width, n.height).is_none()
    {
        return Err(format!(
            "{FILE_NAME} holds a rectangle no window has: {} x {} at {}, {}",
            n.width, n.height, n.x, n.y
        ));
    }
    Ok(memory)
}

/// Loads the file: nothing when it is missing; nothing and a warning when it cannot be read or
/// parsed. Blocking (a small file).
pub fn load(path: &Path) -> (Option<WindowMemory>, Option<String>) {
    match std::fs::read_to_string(path) {
        Ok(text) => match parse(&text) {
            Ok(memory) => (Some(memory), None),
            Err(why) => (None, Some(why)),
        },
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => (None, None),
        Err(e) => (
            None,
            Some(format!("{} could not be read: {e}", path.display())),
        ),
    }
}

/// Saves the file: written beside, then renamed over, so a crash mid-write never leaves half a
/// file. Blocking. One writer at a time: the callers share the temporary file's name.
pub fn save(path: &Path, memory: &WindowMemory) -> Result<(), String> {
    let text = serde_json::to_string_pretty(memory).map_err(|e| e.to_string())?;
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)
            .map_err(|e| format!("{} could not be created: {e}", dir.display()))?;
    }
    let tmp = path.with_extension("json.tmp");
    std::fs::write(&tmp, text)
        .map_err(|e| format!("{} could not be written: {e}", tmp.display()))?;
    std::fs::rename(&tmp, path).map_err(|e| format!("{} could not be written: {e}", path.display()))
}

#[cfg(test)]
#[path = "window_memory_tests.rs"]
mod tests;
