//! The stream of a page's frames to the shell (wiki: Browser plugin, decisions 1, 5 and 9;
//! gap G5; build piece 9).
//!
//! The person sees a page as frames the engine draws (CDP's `Page.startScreencast`), never as a
//! frame of the site. Frames are large data, so they never pass a plugin's worker (G5: a view's
//! message is capped at 1 MB): the shell reads them from the core, on its own WebSocket, as a
//! **stream** it starts and stops per page. This module holds the stream's pure parts: the
//! settings the shell asks for ([`CastSettings`]), a frame ([`Frame`]), the port the engine
//! answers through ([`Screencasts`], [`FrameSink`]), the pacing ([`Pacer`]) and who may watch
//! which page ([`may_watch`]).
//!
//! **Only while on screen** (decision 5): the browser casts a page only while at least one
//! viewer watches it; the shell starts a stream when it shows a page and stops it when it hides
//! it, so a hidden page sends nothing (decision 9: of eight page tabs, only the visible one
//! streams).
//!
//! **Paced by acknowledgement:** the browser sends its next frame only once the last is
//! acknowledged; the core acknowledges a frame to the browser once a viewer has taken it, and a
//! viewer takes a frame only once it has acknowledged its previous one. So a viewer that stops
//! reading holds at most one frame on its way and the browser at most one more, never a queue.

use super::request::{HEIGHTS, WIDTHS};
use super::{BrowserFailure, PageOwner, Size};
use crate::ids::WorkspaceSlug;
use serde::{Deserialize, Serialize};
use std::sync::Arc;
use ts_rs::TS;

mod pacer;
pub mod relay;
mod watch;

pub use pacer::{CastAction, Pacer};
pub use relay::{RelayInput, RelayQueue, RelayRefusal, may_relay};
pub use watch::{WatchFacts, WatchRefusal, may_watch};

/// The narrowest and widest frame a viewer may ask for, in pixels.
pub const MIN_FRAME_SIDE: u32 = 16;
/// The widest frame: a 4K window.
pub const MAX_FRAME_WIDTH: u32 = 3840;
/// The tallest frame.
pub const MAX_FRAME_HEIGHT: u32 = 2160;
/// The JPEG quality when the viewer names none: sharp text at about a tenth of a PNG's bytes.
pub const DEFAULT_QUALITY: u8 = 70;
/// The frames' type: the browser casts JPEG (smaller than PNG for a page's photos and
/// gradients, and the shell decodes it natively).
pub const FRAME_MIME: &str = "image/jpeg";

/// One stream: a viewer watching one page. Numbered by the engine, unique for the process's
/// life; the server ties each to the connection that started it, so another connection can
/// neither acknowledge nor stop it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize, TS)]
#[ts(export, rename = "BrowserStreamId", type = "number")]
pub struct StreamId(pub u64);

impl std::fmt::Display for StreamId {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "stream {}", self.0)
    }
}

/// The colour scheme a viewer shows Papote in: the person's tabs it streams take it as their
/// `prefers-color-scheme`, so a page that has not drawn yet (the engine paints it after the
/// system's scheme, dark on a dark Windows) and a page that follows the scheme match Papote.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename = "BrowserColorScheme")]
pub enum ColorScheme {
    /// Papote's light theme.
    Light,
    /// Papote's dark theme.
    Dark,
}

impl ColorScheme {
    /// The value of the `prefers-color-scheme` media feature.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Light => "light",
            Self::Dark => "dark",
        }
    }
}

/// What a viewer asks of the frames: at most `max_width` × `max_height` pixels (the browser
/// scales the page down to fit, keeping its shape, never up), JPEG of `quality`. Several viewers
/// of one page share one cast, made to the largest of their asks.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CastSettings {
    /// The widest frame, in pixels.
    pub max_width: u32,
    /// The tallest frame, in pixels.
    pub max_height: u32,
    /// JPEG quality, 1 to 100.
    pub quality: u8,
    /// The size the viewer's page should have, in CSS pixels, when the viewer asked the person's
    /// own page to follow its box ([`CastSettings::following`]). An agent's page ignores it.
    pub viewport: Option<Size>,
    /// The scheme the person's own page (and its tabs) should prefer, when the viewer gave one
    /// ([`CastSettings::themed`]); `None` leaves the page's as it is. An agent's page ignores it.
    pub color_scheme: Option<ColorScheme>,
}

impl CastSettings {
    /// The settings a viewer asked for, checked: sides of [`MIN_FRAME_SIDE`] to
    /// [`MAX_FRAME_WIDTH`] × [`MAX_FRAME_HEIGHT`], quality 1 to 100 ([`DEFAULT_QUALITY`] when
    /// absent).
    pub fn new(
        max_width: u32,
        max_height: u32,
        quality: Option<u8>,
    ) -> Result<Self, BrowserFailure> {
        let side = |name: &str, value: u32, max: u32| {
            if (MIN_FRAME_SIDE..=max).contains(&value) {
                Ok(value)
            } else {
                Err(BrowserFailure::Invalid(format!(
                    "{name} must be {MIN_FRAME_SIDE} to {max} pixels, not {value}"
                )))
            }
        };
        let quality = quality.unwrap_or(DEFAULT_QUALITY);
        if !(1..=100).contains(&quality) {
            return Err(BrowserFailure::Invalid(format!(
                "quality must be 1 to 100, not {quality}"
            )));
        }
        Ok(Self {
            max_width: side("maxWidth", max_width, MAX_FRAME_WIDTH)?,
            max_height: side("maxHeight", max_height, MAX_FRAME_HEIGHT)?,
            quality,
            viewport: None,
            color_scheme: None,
        })
    }

    /// The same settings, asking the person's own page (and its tabs) to prefer `scheme`;
    /// `None` asks nothing.
    pub fn themed(self, scheme: Option<ColorScheme>) -> Self {
        Self {
            color_scheme: scheme,
            ..self
        }
    }

    /// The same settings, asking the person's own page (and its tabs) to take the frame's size in
    /// CSS pixels as its viewport: `max_width` × `max_height` over `pixel_ratio` (the shell's
    /// `devicePixelRatio`; 1 when it is not a positive number), within a page's size bounds.
    pub fn following(self, pixel_ratio: f64) -> Self {
        Self {
            viewport: Some(Size {
                width: css_side(self.max_width, pixel_ratio, &WIDTHS),
                height: css_side(self.max_height, pixel_ratio, &HEIGHTS),
            }),
            ..self
        }
    }

    /// The settings that serve both: the larger of each.
    pub fn widest(self, other: Self) -> Self {
        let viewport = match (self.viewport, other.viewport) {
            (Some(a), Some(b)) => Some(Size {
                width: a.width.max(b.width),
                height: a.height.max(b.height),
            }),
            (a, b) => a.or(b),
        };
        Self {
            max_width: self.max_width.max(other.max_width),
            max_height: self.max_height.max(other.max_height),
            quality: self.quality.max(other.quality),
            viewport,
            // The latest viewer's: the person sees Papote in one theme at a time.
            color_scheme: other.color_scheme.or(self.color_scheme),
        }
    }
}

/// `pixels` device pixels as CSS pixels at `pixel_ratio` (1 when it is not a positive number,
/// at most 8), held to `bounds`.
fn css_side(pixels: u32, pixel_ratio: f64, bounds: &std::ops::RangeInclusive<u32>) -> u32 {
    let ratio = if pixel_ratio.is_finite() && pixel_ratio > 0.0 {
        pixel_ratio.min(8.0)
    } else {
        1.0
    };
    // At most a frame's side (4 digits) over a ratio of 1/8 at worst: never negative nor huge.
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let css = (f64::from(pixels) / ratio).round() as u32;
    css.clamp(*bounds.start(), *bounds.end())
}

/// Where the page was when the browser drew a frame: what the shell needs to map a point of
/// the picture to the page (piece 10's input relay) and to tell its size. As CDP's
/// `Page.ScreencastFrameMetadata`.
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename = "BrowserFrameMeta")]
pub struct FrameMeta {
    /// Top offset of the page in the frame, in CSS pixels (0 for a headless page).
    pub offset_top: f64,
    /// The page's zoom.
    pub page_scale_factor: f64,
    /// The page's width, in CSS pixels (the window's, 1280 by default).
    pub device_width: f64,
    /// The page's height, in CSS pixels.
    pub device_height: f64,
    /// Horizontal scroll, in CSS pixels.
    pub scroll_offset_x: f64,
    /// Vertical scroll, in CSS pixels.
    pub scroll_offset_y: f64,
    /// When the frame was drawn, in seconds since the Unix epoch, when the browser says.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub timestamp: Option<f64>,
}

/// One frame of a page: its number in the page's cast (from 1, increasing; a viewer acknowledges
/// it by that number), the JPEG as the browser sent it, in base64, and where the page was.
#[derive(Debug, Clone, PartialEq)]
pub struct Frame {
    /// The frame's number in this page's cast, from 1.
    pub number: u64,
    /// The JPEG, base64 as CDP sends it: passed on unchanged, never decoded.
    pub data: Arc<str>,
    /// Where the page was.
    pub meta: FrameMeta,
}

/// Where one viewer's frames go: the server's connection that started the stream.
pub trait FrameSink: Send + Sync {
    /// Hands `frame` of `stream` to the viewer. `false` when the viewer is gone (its connection
    /// closed or stopped reading), which ends its stream.
    fn frame(&self, stream: StreamId, frame: &Frame) -> bool;
    /// The watched page opened (`true`: frames will come) or closed (`false`: the engine
    /// stopped, or its owner's page was closed; frames resume if it opens again).
    fn live(&self, stream: StreamId, live: bool) -> bool;
}

/// A stream as started: its id and whether the page is open now.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Watching {
    /// The stream.
    pub stream: StreamId,
    /// Whether `page` has a page open now. A stream on an owner with none waits for one: it
    /// follows the owner, so a page opened later (or again after the idle stop) streams too.
    pub live: bool,
}

/// The engine's side of the streams: the server's browser (`papote-browser`); [`NoScreencasts`]
/// where there is none. Who may watch which page is the server's check ([`may_watch`]), made
/// before it calls [`Screencasts::watch`].
pub trait Screencasts: Send + Sync {
    /// Starts streaming `page` to `sink` with `settings` until [`Screencasts::stop`], or until
    /// the sink says it is gone. Starts no engine and opens no page. Made for no workspace: the
    /// person's page and tabs it names are those of callers of none, as
    /// [`super::BrowserSource::call`].
    fn watch(
        &self,
        page: PageOwner,
        settings: CastSettings,
        sink: Arc<dyn FrameSink>,
    ) -> Result<Watching, BrowserFailure>;

    /// [`Screencasts::watch`] for a view of `workspace`: [`PageOwner::Person`] is that
    /// workspace's active tab (a first tab is made there when it has none), and a
    /// [`PageOwner::Tab`] of another workspace is refused exactly as one that is not open, so
    /// its frames, and the input sent over the stream, never reach it. The server names the
    /// workspace the stream was allowed for ([`may_watch`]).
    fn watch_for(
        &self,
        workspace: &WorkspaceSlug,
        page: PageOwner,
        settings: CastSettings,
        sink: Arc<dyn FrameSink>,
    ) -> Result<Watching, BrowserFailure>;
    /// The viewer of `stream` has drawn frame `frame`: it may take the next. `false` when no
    /// such stream runs. An acknowledgement of a frame other than the last sent is ignored.
    fn ack(&self, stream: StreamId, frame: u64) -> bool;
    /// Stops `stream`; `false` when it was not running. The page's cast stops with its last
    /// viewer.
    fn stop(&self, stream: StreamId) -> bool;
    /// Sends the person's `input` to the page `stream` watches (piece 10), after the events
    /// already waiting for it ([`RelayQueue`]): answers once queued, not once the page took it.
    /// Who may send input to which page is the server's check ([`may_relay`]), made first.
    /// Refused for a stream not running, a browser shortcut (decision 15), or a page that is not
    /// taking input.
    fn input(&self, stream: StreamId, input: RelayInput) -> Result<(), BrowserFailure>;
    /// The person takes over (`on`) the agent's page `stream` watches, or releases it (piece
    /// 13, decision 7): while held, that page takes the person's input and its agent's calls
    /// answer `page-in-use`. One stream holds a page at a time: taking a page another stream
    /// holds is refused. A stopped stream releases what it held. Answers whether the stream
    /// holds the page now.
    fn take_over(&self, stream: StreamId, on: bool) -> Result<bool, BrowserFailure>;
    /// Whether `stream` holds its page (taken over and not released).
    fn holds_page(&self, stream: StreamId) -> bool;
}

/// What an agent's call answers while the person holds its page (decision 7).
pub const PAGE_IN_USE: &str = "page-in-use: the person has taken over this page in the Browser \
     tab; wait, then try again once they release it";

/// No browser: every stream is refused.
#[derive(Debug, Clone, Copy, Default)]
pub struct NoScreencasts;

impl Screencasts for NoScreencasts {
    fn watch(
        &self,
        _page: PageOwner,
        _settings: CastSettings,
        _sink: Arc<dyn FrameSink>,
    ) -> Result<Watching, BrowserFailure> {
        Err(BrowserFailure::Failed(
            "this Papote has no browser service".into(),
        ))
    }

    fn watch_for(
        &self,
        _workspace: &WorkspaceSlug,
        page: PageOwner,
        settings: CastSettings,
        sink: Arc<dyn FrameSink>,
    ) -> Result<Watching, BrowserFailure> {
        self.watch(page, settings, sink)
    }

    fn ack(&self, _stream: StreamId, _frame: u64) -> bool {
        false
    }

    fn stop(&self, _stream: StreamId) -> bool {
        false
    }

    fn input(&self, stream: StreamId, _input: RelayInput) -> Result<(), BrowserFailure> {
        Err(BrowserFailure::Failed(format!("{stream} is not running")))
    }

    fn take_over(&self, stream: StreamId, _on: bool) -> Result<bool, BrowserFailure> {
        Err(BrowserFailure::Failed(format!("{stream} is not running")))
    }

    fn holds_page(&self, _stream: StreamId) -> bool {
        false
    }
}

#[cfg(test)]
#[path = "screencast_tests.rs"]
mod tests;
