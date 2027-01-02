//! A person's tab takes the theme its stream names as its `prefers-color-scheme`, on a real
//! engine: a page that has not drawn (a blank tab) is painted in that scheme, not the system's
//! (the black block of a dark Windows under Papote's light theme).
//! On Windows a browser must be found; elsewhere a machine with none skips, saying so.

use crate::common;

use base64::Engine as _;
use common::browser;
use papote_browser::Browser;
use papote_core::plugin::browser::screencast::{
    CastSettings, ColorScheme, Frame, FrameSink, StreamId,
};
use papote_core::plugin::browser::{
    BrowserAnswer, BrowserRequest, BrowserSource, PageAccess, PageOwner,
};
use serde_json::{Value, json};
use std::sync::Arc;
use std::time::{Duration, Instant};

/// How long the engine may take to paint the page in its new scheme.
const REPAINT: Duration = Duration::from_secs(10);

/// A viewer that takes every frame.
struct Viewer;

impl FrameSink for Viewer {
    fn frame(&self, _: StreamId, _: &Frame) -> bool {
        true
    }

    fn live(&self, _: StreamId, _: bool) -> bool {
        true
    }
}

async fn person(browser: &Browser, method: &str, params: Value) -> BrowserAnswer {
    let request = BrowserRequest::parse(method, &params).expect("params");
    browser
        .call(PageOwner::Person, PageAccess::Unrestricted, request)
        .await
        .unwrap_or_else(|e| panic!("{method}: {e}"))
}

/// The colour at the middle of the person's page, from a screenshot.
async fn middle(browser: &Browser) -> [u8; 3] {
    let BrowserAnswer::Screenshot(shot) = person(browser, "browser.screenshot", json!({})).await
    else {
        panic!("a screenshot")
    };
    let bytes = base64::engine::general_purpose::STANDARD
        .decode(&shot.data)
        .expect("base64");
    let mut decoder = png::Decoder::new(std::io::Cursor::new(bytes));
    decoder.set_transformations(png::Transformations::EXPAND | png::Transformations::ALPHA);
    let mut reader = decoder.read_info().expect("a PNG");
    let mut buffer = vec![0; reader.output_buffer_size().expect("a size")];
    let info = reader.next_frame(&mut buffer).expect("a frame");
    let i = (((info.height / 2) * info.width + info.width / 2) * 4) as usize;
    [buffer[i], buffer[i + 1], buffer[i + 2]]
}

/// Waits until the middle of the person's page is `light` (white) or dark, and answers it.
async fn becomes(browser: &Browser, light: bool) -> [u8; 3] {
    let until = Instant::now() + REPAINT;
    loop {
        let colour = middle(browser).await;
        let is_light = colour.iter().all(|c| *c > 200);
        let is_dark = colour.iter().all(|c| *c < 60);
        if (light && is_light) || (!light && is_dark) {
            return colour;
        }
        assert!(Instant::now() < until, "never light={light}: {colour:?}");
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
}

fn themed(scheme: ColorScheme) -> CastSettings {
    CastSettings::new(640, 400, None)
        .expect("settings")
        .themed(Some(scheme))
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_tab_not_drawn_yet_is_painted_in_the_theme_its_stream_names() {
    let data = tempfile::tempdir().expect("a folder");
    let Some(browser) = browser(&data).await else {
        return;
    };
    person(&browser, "browser.tab_new", json!({})).await;
    let casts = browser.screencasts();
    let watch = |scheme| {
        casts
            .watch(PageOwner::Person, themed(scheme), Arc::new(Viewer))
            .expect("a stream")
            .stream
    };

    // Whatever the system's scheme, the blank tab follows the stream's.
    let dark = watch(ColorScheme::Dark);
    becomes(&browser, false).await;
    casts.stop(dark);
    let light = watch(ColorScheme::Light);
    becomes(&browser, true).await;
    casts.stop(light);
    // A navigation that never commits shows that same undrawn page, in the same colour
    // (measured: see `screencast_run.rs`); a screenshot waits for its commit, so it is not
    // looked at here.
}
