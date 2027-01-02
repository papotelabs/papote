//! `wheel` on a page (piece 3): real mouse-wheel events (`Input.dispatchMouseEvent`,
//! `mouseWheel`) at an element or a point, each step left to settle, and what scrolled. Nothing
//! is scrolled into view first: a wheel bug is about where the pointer is.

use crate::client::CdpError;
use crate::input_scripts as js;
use crate::locate::added;
use crate::page::{Page, failed};
use crate::scripts;
use papote_core::plugin::browser::{
    BrowserFailure, Point, ScrollContainer, ScrollOffset, Scrolled, WheelAt, WheelParams, Wheeled,
};
use serde_json::{Value, json};
use std::time::Duration;
use tokio::time::Instant;

/// How often the scroll offsets are read while a step settles.
const SETTLE_EVERY: Duration = Duration::from_millis(16);
/// How long the offsets must stay put for a step to have settled.
const SETTLE_STILL: Duration = Duration::from_millis(100);
/// The longest a step is waited for (a smooth scroll runs a few hundred ms).
const SETTLE_AT_MOST: Duration = Duration::from_secs(2);

/// How long the browser has to take one wheel event. It answers once the page has handled it,
/// which a page that renders no frames never does.
const WHEEL_ANSWER: Duration = Duration::from_secs(5);

/// The scroll containers' offsets, the document's first, as `read` `as: "scroll"` names them.
type Offsets = Vec<(String, ScrollOffset)>;

impl Page {
    /// `browser.wheel`.
    pub(crate) async fn wheel(&self, params: &WheelParams) -> Result<Wheeled, BrowserFailure> {
        self.to_front().await?;
        let answer = self.wheel_at(params).await;
        self.release_input().await;
        answer
    }

    async fn wheel_at(&self, params: &WheelParams) -> Result<Wheeled, BrowserFailure> {
        let at = match params.at() {
            Some(WheelAt::Element(locator)) => {
                let element = self.element(&locator).await?;
                let centre = self
                    .call_on(&element.object_id, js::VISIBLE_CENTRE, &[])
                    .await?;
                serde_json::from_value::<Point>(centre).map_err(|_| {
                    BrowserFailure::Failed(format!(
                        "no part of {} is inside the window; wheel scrolls nothing into view: \
                         wheel over what holds it, or give x and y",
                        self.page_words(&element.description)
                    ))
                })?
            }
            Some(WheelAt::Point { x, y }) => {
                let (width, height) = (f64::from(self.size.width), f64::from(self.size.height));
                if x >= width || y >= height {
                    return Err(BrowserFailure::Failed(format!(
                        "the point ({x}, {y}) is outside the window, which is {} by {}",
                        self.size.width, self.size.height
                    )));
                }
                Point { x, y }
            }
            None => {
                return Err(BrowserFailure::Invalid(
                    "browser.wheel: name an element or a point".into(),
                ));
            }
        };
        let over = self
            .evaluate(&js::element_at(at.x, at.y))
            .await?
            .as_str()
            .unwrap_or("nothing")
            .to_owned();
        let before = self.problems();
        let first = self.offsets().await?;
        self.call(
            "Input.dispatchMouseEvent",
            json!({ "type": "mouseMoved", "x": at.x, "y": at.y }),
        )
        .await?;
        let mut last = first.clone();
        for _ in 0..params.steps() {
            let event = json!({
                "type": "mouseWheel", "x": at.x, "y": at.y,
                "deltaX": params.delta_x.unwrap_or(0), "deltaY": params.delta_y.unwrap_or(0),
            });
            self.client
                .call(
                    Some(self.session()),
                    "Input.dispatchMouseEvent",
                    event,
                    WHEEL_ANSWER,
                )
                .await
                .map_err(wheel_failure)?;
            last = self.settle(last).await?;
        }
        let url = self.place().await.map(|p| p.url).unwrap_or_default();
        Ok(Wheeled {
            at,
            over,
            scrolled: moved(&first, &last),
            url,
            problems: added(before, self.problems()),
        })
    }

    /// The scroll containers' offsets now.
    async fn offsets(&self) -> Result<Offsets, BrowserFailure> {
        let value: Value = self.evaluate(&scripts::scroll_containers()).await?;
        let containers = serde_json::from_value::<Vec<ScrollContainer>>(value)
            .map_err(|e| BrowserFailure::Failed(format!("unreadable containers: {e}")))?;
        Ok(containers
            .into_iter()
            .map(|c| {
                let offset = ScrollOffset {
                    top: c.scroll_top,
                    left: c.scroll_left,
                };
                (c.selector, offset)
            })
            .collect())
    }

    /// Reads the offsets until they have stayed put for [`SETTLE_STILL`], at most
    /// [`SETTLE_AT_MOST`]; answers the last read.
    async fn settle(&self, mut last: Offsets) -> Result<Offsets, BrowserFailure> {
        let started = Instant::now();
        let mut still_since = Instant::now();
        while started.elapsed() < SETTLE_AT_MOST {
            tokio::time::sleep(SETTLE_EVERY).await;
            let now = self.offsets().await?;
            if now != last {
                last = now;
                still_since = Instant::now();
            } else if still_since.elapsed() >= SETTLE_STILL {
                break;
            }
        }
        Ok(last)
    }
}

/// A wheel event the browser did not take, as the request's failure: unanswered in time means
/// the page renders no frames; any other failure (the browser stopped, a protocol error) says
/// what it was.
fn wheel_failure(error: CdpError) -> BrowserFailure {
    match error {
        CdpError::Timeout { .. } => BrowserFailure::Failed(format!(
            "the page did not take the wheel event within {} s: it renders no frames (hidden \
             behind another tab?)",
            WHEEL_ANSWER.as_secs()
        )),
        other => failed(other),
    }
}

/// Every container of `after` whose offsets differ from `before`'s, in `after`'s order.
fn moved(before: &Offsets, after: &Offsets) -> Vec<Scrolled> {
    after
        .iter()
        .filter_map(|(selector, now)| {
            let (_, was) = before.iter().find(|(s, _)| s == selector)?;
            let changed = (was.top - now.top).abs() >= 0.5 || (was.left - now.left).abs() >= 0.5;
            changed.then(|| Scrolled {
                selector: selector.clone(),
                before: *was,
                after: *now,
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(top: f64, left: f64) -> ScrollOffset {
        ScrollOffset { top, left }
    }

    #[test]
    fn only_an_unanswered_wheel_blames_the_frames_and_the_message_reads_whole() {
        let timeout = wheel_failure(CdpError::Timeout {
            method: "Input.dispatchMouseEvent".into(),
            seconds: 5,
        });
        let BrowserFailure::Failed(text) = timeout else {
            panic!("a failure")
        };
        assert!(text.contains("renders no frames (hidden"), "{text}");
        assert!(!text.contains("  "), "no run of spaces: {text:?}");
        let stopped = wheel_failure(CdpError::Closed);
        assert!(
            matches!(&stopped, BrowserFailure::Failed(m) if m == "the browser has stopped"),
            "{stopped:?}"
        );
    }

    #[test]
    fn moved_lists_what_changed_in_the_order_it_is_read() {
        let before = vec![
            ("html".into(), at(0.0, 0.0)),
            ("#list".into(), at(0.0, 0.0)),
        ];
        let after = vec![
            ("html".into(), at(40.0, 0.0)),
            ("#list".into(), at(0.2, 0.0)),
            ("#new".into(), at(10.0, 0.0)),
        ];
        let scrolled = moved(&before, &after);
        assert_eq!(scrolled.len(), 1, "{scrolled:?}");
        assert_eq!(scrolled[0].selector, "html");
        assert_eq!(scrolled[0].after.top, 40.0);
    }
}
