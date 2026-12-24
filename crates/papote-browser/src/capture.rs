//! `browser.screenshot` (build piece 6): the window, the whole page or one element, taken by
//! the browser itself (`Page.captureScreenshot`), sized for the model and the plugin's message
//! line, and saved as a file in Papote's data folder.

use crate::client::CdpError;
use crate::input_scripts as js;
use crate::page::{Page, failed};
use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use papote_core::attachment::{ImageLimits, ImageMime, check_image};
use papote_core::plugin::browser::{
    BrowserFailure, SCREENSHOT_CUT, SCREENSHOT_MAX_BYTES, SCREENSHOT_MAX_SIDE, Screenshot,
    ScreenshotParams, ShotOf, ShotTarget,
};
use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use tokio::time::Instant;

/// The encodings tried, in order, until one is at most [`SCREENSHOT_MAX_BYTES`]: PNG, whose
/// text stays sharp, then JPEG of falling quality for a page of photographs.
const ENCODINGS: [(&str, Option<u8>); 4] = [
    ("png", None),
    ("jpeg", Some(85)),
    ("jpeg", Some(70)),
    ("jpeg", Some(50)),
];
/// The encodings of a `.jpg` / `.jpeg` `saveTo`: JPEG only.
const JPEG_ENCODINGS: [(&str, Option<u8>); 3] =
    [("jpeg", Some(85)), ("jpeg", Some(70)), ("jpeg", Some(50))];

/// The format a screenshot is wanted in, from the extension of its `saveTo`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Wanted {
    /// No `saveTo`: PNG, then JPEG when the PNG is too large.
    Any,
    /// A `.png` `saveTo`: PNG, refused when it is too large.
    Png,
    /// A `.jpg` / `.jpeg` `saveTo`: JPEG only.
    Jpeg,
}

impl Wanted {
    /// The format `params`' `saveTo` asks for.
    pub(crate) fn of(params: &ScreenshotParams) -> Self {
        let extension = params
            .save_to
            .as_deref()
            .and_then(|p| Path::new(p).extension())
            .and_then(|e| e.to_str())
            .map(str::to_ascii_lowercase);
        match extension.as_deref() {
            Some("jpg" | "jpeg") => Self::Jpeg,
            Some("png") => Self::Png,
            _ => Self::Any,
        }
    }

    /// The encodings to try, in order.
    fn ladder(self) -> &'static [(&'static str, Option<u8>)] {
        match self {
            Self::Jpeg => &JPEG_ENCODINGS,
            Self::Any | Self::Png => &ENCODINGS,
        }
    }
}
/// How long all the encodings of one screenshot may take together: a long page is painted
/// beyond the window first, and the whole call stays under the 120 s a plugin's request waits.
const CAPTURE_BUDGET: Duration = Duration::from_secs(90);
/// How many screenshots are kept in an owner's folder; older ones are deleted as new ones come.
pub(crate) const KEPT: usize = 100;

/// A part of the page, in CSS pixels from the document's top-left corner.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Region {
    pub(crate) x: f64,
    pub(crate) y: f64,
    pub(crate) width: f64,
    pub(crate) height: f64,
}

/// `region` cut at [`SCREENSHOT_CUT`] a side, the scale that brings its longer side to at most
/// [`SCREENSHOT_MAX_SIDE`] pixels (never above 1), and whether it was cut. `None` for a region
/// with nothing to show.
pub(crate) fn fit(region: Region) -> Option<(Region, f64, bool)> {
    let cut_at = f64::from(SCREENSHOT_CUT);
    let finite = [region.x, region.y, region.width, region.height]
        .iter()
        .all(|v| v.is_finite());
    if !finite || region.width < 1.0 || region.height < 1.0 {
        return None;
    }
    let cut = region.width > cut_at || region.height > cut_at;
    let clip = Region {
        width: region.width.min(cut_at),
        height: region.height.min(cut_at),
        ..region
    };
    let longer = clip.width.max(clip.height);
    let scale = (f64::from(SCREENSHOT_MAX_SIDE) / longer).min(1.0);
    Some((clip, scale, cut))
}

/// One encoded image.
pub(crate) struct Shot {
    pub(crate) mime: ImageMime,
    /// The image, base64, as the browser sent it.
    pub(crate) data: String,
    pub(crate) bytes: Vec<u8>,
}

impl Page {
    /// Takes what `params` names, saves it in `folder` and answers it.
    pub(crate) async fn screenshot(
        &self,
        params: &ScreenshotParams,
        folder: &Path,
    ) -> Result<Screenshot, BrowserFailure> {
        // A page behind another renders no frames, and a capture would wait for one.
        self.to_front().await?;
        let (region, beyond, of, element) = match params.target() {
            ShotTarget::Viewport => (self.viewport().await?, false, ShotOf::Viewport, None),
            ShotTarget::FullPage => (self.whole_page().await?, true, ShotOf::FullPage, None),
            ShotTarget::Element(locator) => {
                let found = self.element(&locator).await;
                let measured = match &found {
                    Ok(element) => {
                        self.call_on(&element.object_id, &js::document_box(), &[])
                            .await
                    }
                    Err(e) => Err(e.clone()),
                };
                self.release_input().await;
                let element = found?;
                let region = region_of(&measured?);
                (region, true, ShotOf::Element, Some(element.description))
            }
        };
        let Some((clip, scale, cut)) = fit(region) else {
            return Err(BrowserFailure::Failed(match element {
                Some(element) => format!("{element} is not visible: it has no size"),
                None => "the page has no size to take".into(),
            }));
        };
        // Outlines go up after the target is measured (an element was scrolled into view) and
        // come down whatever the capture answers.
        let mut highlighted = Vec::new();
        let taken = if params.highlight.is_empty() {
            self.capture(clip, scale, beyond, Wanted::of(params)).await
        } else {
            let drawn = self.highlight(&params.highlight, !beyond).await;
            let taken = match drawn {
                Ok(done) => {
                    highlighted = done;
                    self.capture(clip, scale, beyond, Wanted::of(params)).await
                }
                Err(e) => Err(e),
            };
            self.clear_highlight().await;
            taken
        };
        let shot = taken?;
        let facts = check_image(&shot.bytes, &ImageLimits::default())
            .map_err(|e| BrowserFailure::Failed(format!("the screenshot is unusable: {e}")))?;
        let path = save(folder, &shot).await?;
        let place = self.place().await?;
        Ok(Screenshot {
            url: place.url,
            title: place.title,
            of,
            element,
            mime_type: shot.mime.as_str().into(),
            width: facts.width,
            height: facts.height,
            bytes: u32::try_from(shot.bytes.len()).unwrap_or(u32::MAX),
            data: shot.data,
            scale,
            cut,
            path: path.to_string_lossy().into_owned(),
            saved_to: None,
            highlighted,
        })
    }

    /// The window: where the page is scrolled to, and the window's whole size, its scroll bar
    /// included (the visual viewport's own width leaves the bar out).
    async fn viewport(&self) -> Result<Region, BrowserFailure> {
        let metrics = self.call("Page.getLayoutMetrics", json!({})).await?;
        let number = |key: &str| {
            metrics
                .pointer(&format!("/cssVisualViewport/{key}"))
                .and_then(Value::as_f64)
                .unwrap_or(0.0)
        };
        Ok(Region {
            x: number("pageX"),
            y: number("pageY"),
            width: f64::from(self.size.width),
            height: f64::from(self.size.height),
        })
    }

    /// The whole page, from its top-left corner.
    async fn whole_page(&self) -> Result<Region, BrowserFailure> {
        let metrics = self.call("Page.getLayoutMetrics", json!({})).await?;
        let number = |key: &str| {
            metrics
                .pointer(&format!("/cssContentSize/{key}"))
                .and_then(Value::as_f64)
                .unwrap_or(0.0)
        };
        Ok(Region {
            x: 0.0,
            y: 0.0,
            width: number("width"),
            height: number("height"),
        })
    }

    /// `clip` at `scale`, in the first encoding of [`ENCODINGS`] that fits
    /// [`SCREENSHOT_MAX_BYTES`]. `beyond`: paint past the window (the whole page, an element).
    async fn capture(
        &self,
        clip: Region,
        scale: f64,
        beyond: bool,
        wanted: Wanted,
    ) -> Result<Shot, BrowserFailure> {
        encode_within(
            clip,
            scale,
            beyond,
            wanted,
            CAPTURE_BUDGET,
            |params, timeout| {
                self.client.call(
                    Some(self.session()),
                    "Page.captureScreenshot",
                    params,
                    timeout,
                )
            },
        )
        .await
    }
}

/// `clip` at `scale` through `take` (`Page.captureScreenshot` with its params and how long it
/// may wait), in the first encoding of [`ENCODINGS`] that fits [`SCREENSHOT_MAX_BYTES`], all
/// of them within `budget`: one deadline for the whole loop, so a slow page never makes the
/// call outlast the plugin's request.
pub(crate) async fn encode_within<F, Fut>(
    clip: Region,
    scale: f64,
    beyond: bool,
    wanted: Wanted,
    budget: Duration,
    take: F,
) -> Result<Shot, BrowserFailure>
where
    F: Fn(Value, Duration) -> Fut,
    Fut: std::future::Future<Output = Result<Value, CdpError>>,
{
    let deadline = Instant::now() + budget;
    let over = || {
        BrowserFailure::Failed(format!(
            "the screenshot took over {} s; take one element instead",
            budget.as_secs()
        ))
    };
    let mut last = 0;
    for (format, quality) in wanted.ladder() {
        if wanted == Wanted::Png && *format != "png" {
            return Err(BrowserFailure::Failed(format!(
                "the screenshot is {last} bytes as a PNG, over the {SCREENSHOT_MAX_BYTES} a \
                 screenshot may be, and saveTo ends in .png: name the file .jpg or .jpeg, or \
                 take a smaller part"
            )));
        }
        let mut params = json!({
            "format": format,
            "clip": { "x": clip.x, "y": clip.y, "width": clip.width,
                      "height": clip.height, "scale": scale },
            "captureBeyondViewport": beyond,
            "fromSurface": true,
        });
        if let Some(quality) = quality {
            params["quality"] = json!(*quality);
        }
        let left = deadline.saturating_duration_since(Instant::now());
        if left.is_zero() {
            return Err(over());
        }
        let taken = match take(params, left).await {
            Ok(taken) => taken,
            Err(CdpError::Timeout { .. }) => return Err(over()),
            Err(other) => return Err(failed(other)),
        };
        let data = taken
            .get("data")
            .and_then(Value::as_str)
            .ok_or_else(|| BrowserFailure::Failed("the browser sent no image".into()))?;
        let bytes = STANDARD.decode(data).map_err(|e| {
            BrowserFailure::Failed(format!("the browser's image is not base64: {e}"))
        })?;
        last = bytes.len();
        if bytes.len() <= SCREENSHOT_MAX_BYTES {
            let mime = if *format == "png" {
                ImageMime::Png
            } else {
                ImageMime::Jpeg
            };
            return Ok(Shot {
                mime,
                data: data.to_owned(),
                bytes,
            });
        }
    }
    Err(BrowserFailure::Failed(format!(
        "the screenshot is {last} bytes even as a JPEG of quality 50, over the \
         {SCREENSHOT_MAX_BYTES} a screenshot may be; take one element instead"
    )))
}

/// The region an element's `document_box` measured.
fn region_of(measured: &Value) -> Region {
    let number = |key: &str| measured.get(key).and_then(Value::as_f64).unwrap_or(0.0);
    Region {
        x: number("x"),
        y: number("y"),
        width: number("width"),
        height: number("height"),
    }
}

/// Saves `shot` in `folder` under a new name, the oldest first by name, and deletes what is
/// past the last [`KEPT`] there.
async fn save(folder: &Path, shot: &Shot) -> Result<PathBuf, BrowserFailure> {
    let unsaved = |e: std::io::Error| {
        BrowserFailure::Failed(format!(
            "could not save the screenshot in {}: {e}",
            folder.display()
        ))
    };
    tokio::fs::create_dir_all(folder).await.map_err(unsaved)?;
    let path = folder.join(file_name(shot.mime));
    tokio::fs::write(&path, &shot.bytes)
        .await
        .map_err(unsaved)?;
    prune(folder).await;
    Ok(path)
}

/// A new file name: the time in ms, then a count, so names sort as they were taken.
pub(crate) fn file_name(mime: ImageMime) -> String {
    static COUNT: AtomicU64 = AtomicU64::new(0);
    let ms = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or(0);
    let n = COUNT.fetch_add(1, Ordering::Relaxed) % 1_000_000;
    let extension = if mime == ImageMime::Jpeg {
        "jpg"
    } else {
        "png"
    };
    format!("shot-{ms:015}-{n:06}.{extension}")
}

/// Deletes the screenshots of `folder` older than the last [`KEPT`]. A failure leaves them: the
/// next save tries again.
pub(crate) async fn prune(folder: &Path) {
    let Ok(mut entries) = tokio::fs::read_dir(folder).await else {
        return;
    };
    let mut names = Vec::new();
    while let Ok(Some(entry)) = entries.next_entry().await {
        let name = entry.file_name().to_string_lossy().into_owned();
        if name.starts_with("shot-") {
            names.push(name);
        }
    }
    if names.len() <= KEPT {
        return;
    }
    names.sort();
    for name in &names[..names.len() - KEPT] {
        let _ = tokio::fs::remove_file(folder.join(name)).await;
    }
}

#[cfg(test)]
#[path = "capture_tests.rs"]
mod tests;
