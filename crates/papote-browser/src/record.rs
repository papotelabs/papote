//! `browser.record_start` and `browser.record_stop` on the engine: a video of an owner's page.
//!
//! A recording is one more viewer of the owner's cast ([`crate::screencast`]): the person
//! watching the page and a recording coexist, and the cast's pacing applies to it as to any
//! viewer, a frame being handed over only once the last was acknowledged. The recording holds
//! its acknowledgement until the next frame is due, which caps the video's pace at
//! [`Settings::interval`]; the page's frames in between are never drawn, the pacer keeping the
//! latest only. Its own settings are lower than a viewer's (JPEG quality 60, 1280 pixels a
//! side) to keep the browser's work low.
//!
//! One [`Film`] is a task: it draws each frame in an [`Encoder`] (a hidden page that turns the
//! frames into WebM, [`crate::record_encoder`]), draws the last frame again while the page
//! stays still so the video's length is right, and every second appends what the encoder has
//! cut to a `.part` file, copied with its length over the target when the film ends
//! ([`crate::record_file`], which follows no link planted at those names). Its timers come
//! before its frames: a page that never stops repainting has a frame waiting each time the loop
//! turns, and the flush, the repeat and the grace must still come; after each timer's pass a
//! waiting frame comes first, so a flush slower than its period does not starve the frames.
//! A failed drawing still saves what the encoder holds. It ends on a request, at
//! the cap ([`MAX_RECORDING`]), or when its page closed and did not come back within
//! [`Settings::grace`] (an `open` that replaces the page closes it and opens another at once, and
//! the film follows the owner), and in each case saves what it holds. An ended film waits in
//! [`Films`] for the owner's `record_stop`, which answers it once.

use crate::client::CdpClient;
use crate::page::lock;
use crate::record_encoder::PageEncoder;
use crate::record_file::Part;
use crate::screencast::Casts;
use async_trait::async_trait;
use papote_core::plugin::browser::screencast::{
    CastSettings, Frame, FrameSink, Screencasts, StreamId,
};
use papote_core::plugin::browser::{
    BrowserFailure, MAX_RECORDING, PageOwner, RecordStartParams, RecordStarted, Recorded, StoppedBy,
};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::sync::{mpsc, oneshot};
use tokio::task::JoinHandle;
use tokio::time::{Instant, sleep_until};

/// The widest and tallest frame a recording asks of the cast.
const FRAME_SIDE: u32 = 1280;
/// The JPEG quality of a recording's frames.
const QUALITY: u8 = 60;
/// The most one [`Encoder::take`] answers, in bytes. Its base64, a third more, stays far below
/// what one message may carry ([`crate::MAX_MESSAGE`]) and comes well within a call's time,
/// however much video the encoder holds.
pub(crate) const TAKE_MAX: usize = 4 * 1024 * 1024;
const _: () = assert!(TAKE_MAX / 3 * 4 < crate::MAX_MESSAGE / 4);

/// How a film paces itself.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Settings {
    /// The longest it runs.
    pub(crate) cap: Duration,
    /// The shortest time between two frames drawn: 12.5 frames a second at most.
    pub(crate) interval: Duration,
    /// How long after the last drawing the last frame is drawn again, so a page that does not
    /// change still advances the video.
    pub(crate) repeat: Duration,
    /// How often the encoder's chunks are appended to the file.
    pub(crate) flush: Duration,
    /// How long a closed page may take to come back before the film ends.
    pub(crate) grace: Duration,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            cap: MAX_RECORDING,
            interval: Duration::from_millis(80),
            repeat: Duration::from_millis(500),
            flush: Duration::from_secs(1),
            grace: Duration::from_secs(8),
        }
    }
}

/// What a film's page tells it.
#[derive(Debug)]
pub(crate) enum Input {
    /// A frame of the page.
    Frame(Frame),
    /// The page opened (`true`) or closed.
    Live(bool),
}

/// Where a film's frames come from, and how it answers.
pub(crate) struct Feed {
    /// The page's frames and whether it is open. Ends when the cast let the film go.
    pub(crate) rx: mpsc::UnboundedReceiver<Input>,
    /// The frame of this number is drawn: the page may send the next.
    pub(crate) ack: Box<dyn Fn(u64) + Send>,
    /// The film ends: stop watching.
    pub(crate) leave: Box<dyn FnOnce() + Send>,
}

/// What one [`Encoder::take`] gives.
#[derive(Debug, Default)]
pub(crate) struct Taken {
    /// The next part of the video, in the order it was cut: [`TAKE_MAX`] bytes at most.
    pub(crate) bytes: Vec<u8>,
    /// More was cut and waits for the next take.
    pub(crate) more: bool,
}

/// What turns frames into video.
#[async_trait]
pub(crate) trait Encoder: Send {
    /// Draws a frame, a JPEG in base64.
    async fn draw(&mut self, jpeg_base64: &str) -> Result<(), String>;
    /// Draws the last frame again.
    async fn repeat(&mut self) -> Result<(), String>;
    /// The next part of the video cut and not taken yet, [`TAKE_MAX`] bytes at most.
    async fn take(&mut self) -> Result<Taken, String>;
    /// Ends the video: what is left of it waits for [`Encoder::take`].
    async fn finish(&mut self) -> Result<(), String>;
    /// Lets the encoder go.
    async fn close(&mut self);
}

/// One recording, running or ended.
pub(crate) struct Film {
    path: PathBuf,
    stop: Option<oneshot::Sender<StoppedBy>>,
    done: JoinHandle<Result<Recorded, String>>,
}

/// What a film's task holds.
struct Job {
    path: PathBuf,
    part: Part,
    encoder: Box<dyn Encoder>,
    feed: Feed,
    settings: Settings,
    stopped: oneshot::Receiver<StoppedBy>,
}

/// Why the loop of a film ended.
enum Ended {
    By(StoppedBy),
    /// The encoder failed to draw: what it holds can still be taken.
    Broke(String),
    /// A take or its append failed: nothing more is taken.
    Lost(String),
}

impl Film {
    /// Starts a film into `path`, a canonical file whose folder exists: a `.part` file is opened
    /// beside it ([`Part::open`]). When that fails, the encoder and the feed are let go.
    pub(crate) async fn start(
        path: PathBuf,
        mut encoder: Box<dyn Encoder>,
        feed: Feed,
        settings: Settings,
    ) -> Result<Self, String> {
        let part = match Part::open(path.clone()).await {
            Ok(part) => part,
            Err(why) => {
                encoder.close().await;
                (feed.leave)();
                return Err(why);
            }
        };
        let (stop, stopped) = oneshot::channel();
        let job = Job {
            path: path.clone(),
            part,
            encoder,
            feed,
            settings,
            stopped,
        };
        Ok(Self {
            path,
            stop: Some(stop),
            done: tokio::spawn(film(job)),
        })
    }

    /// Whether the film still runs.
    pub(crate) fn running(&self) -> bool {
        !self.done.is_finished()
    }

    /// Ends the film as `by` says, unless it ended already (then as it ended), and answers what
    /// it saved.
    pub(crate) async fn stop(mut self, by: StoppedBy) -> Result<Recorded, String> {
        if let Some(stop) = self.stop.take() {
            let _ = stop.send(by);
        }
        self.done
            .await
            .map_err(|e| format!("the recording stopped unexpectedly: {e}"))?
    }
}

/// Appends the encoder's next take to the `.part`: whether more waits.
async fn flush(encoder: &mut dyn Encoder, part: &mut Part) -> Result<bool, String> {
    let Taken { bytes, more } = encoder.take().await?;
    part.append(&bytes).await?;
    Ok(more && !bytes.is_empty())
}

/// Ends the encoder's video and appends what it holds, in as many takes as that needs.
async fn drain(encoder: &mut dyn Encoder, part: &mut Part) -> Result<(), String> {
    encoder.finish().await?;
    while flush(encoder, part).await? {}
    Ok(())
}

/// Runs a film until it ends, then saves it.
async fn film(job: Job) -> Result<Recorded, String> {
    let Job {
        path,
        mut part,
        mut encoder,
        feed,
        settings,
        mut stopped,
    } = job;
    let Feed { mut rx, ack, leave } = feed;
    let started = Instant::now();
    let cap_at = started + settings.cap;
    let (mut next_flush, mut next_repeat) = (started + settings.flush, started + settings.repeat);
    let (mut gap, mut last_draw): (Option<Instant>, Option<Instant>) = (None, None);
    let mut frames = 0u32;
    // After a timer's pass a waiting frame comes first, so timers whose work outlasts their
    // period still leave the frames a turn each time.
    let mut frames_turn = false;
    let ended = loop {
        let timer = [Some(next_flush), Some(next_repeat), gap]
            .into_iter()
            .flatten()
            .min()
            .unwrap_or(next_flush);
        tokio::select! {
            biased;
            by = &mut stopped => break Ended::By(by.unwrap_or(StoppedBy::PageClosed)),
            () = sleep_until(cap_at) => break Ended::By(StoppedBy::Cap),
            // Before the frames: a page that never stops repainting has one waiting each time.
            () = sleep_until(timer), if !frames_turn => {
                let now = Instant::now();
                if gap.is_some_and(|at| at <= now) {
                    break Ended::By(StoppedBy::PageClosed);
                }
                // The next deadlines count from the end of the work, which may outlast them.
                if now >= next_flush {
                    match flush(&mut *encoder, &mut part).await {
                        // More waits in the encoder: the next take comes at once.
                        Ok(more) => next_flush = Instant::now() + if more {
                            Duration::ZERO
                        } else {
                            settings.flush
                        },
                        Err(why) => break Ended::Lost(why),
                    }
                }
                if now >= next_repeat {
                    if frames > 0 && let Err(why) = encoder.repeat().await {
                        break Ended::Broke(why);
                    }
                    next_repeat = Instant::now() + settings.repeat;
                }
                frames_turn = true;
            }
            got = rx.recv() => {
                frames_turn = false;
                match got {
                    None => break Ended::By(StoppedBy::PageClosed),
                    Some(Input::Live(live)) => {
                        gap = (!live).then(|| Instant::now() + settings.grace);
                    }
                    Some(Input::Frame(frame)) => {
                        if let Some(at) = last_draw {
                            sleep_until(at + settings.interval).await;
                        }
                        let drawn = encoder.draw(&frame.data).await;
                        // Acknowledged either way: the page's next frame is due.
                        ack(frame.number);
                        let now = Instant::now();
                        last_draw = Some(now);
                        next_repeat = now + settings.repeat;
                        match drawn {
                            Ok(()) => frames += 1,
                            Err(why) => break Ended::Broke(why),
                        }
                    }
                }
            }
            // No frame waits: the timers have their turn again.
            () = std::future::ready(()), if frames_turn => frames_turn = false,
        }
    };
    let elapsed = started.elapsed().min(settings.cap);
    leave();
    let (by, mut failure, drains) = match ended {
        Ended::By(by) => (Some(by), None, true),
        Ended::Broke(why) => (None, Some(why), true),
        Ended::Lost(why) => (None, Some(why), false),
    };
    // What the encoder holds is taken after any end but a failed take or append.
    if drains && let Err(why) = drain(&mut *encoder, &mut part).await {
        failure.get_or_insert(why);
    }
    encoder.close().await;
    if let Err(why) = part.flush().await {
        failure.get_or_insert(why);
    }
    if frames == 0 || part.bytes() == 0 {
        part.discard().await;
        return Err(failure.unwrap_or_else(|| {
            "nothing was filmed: the page sent no frame to the recording".into()
        }));
    }
    let duration_ms = u32::try_from(elapsed.as_millis()).unwrap_or(u32::MAX);
    // The encoder writes no length: the saved copy has it, or is the film as it is.
    let bytes = part.save(duration_ms).await?;
    if let Some(why) = failure {
        return Err(format!(
            "{why}; what was filmed before ({bytes} bytes) is saved at {}",
            path.display()
        ));
    }
    Ok(Recorded {
        path: path.to_string_lossy().into_owned(),
        duration_ms,
        bytes,
        frames,
        stopped_by: by.unwrap_or(StoppedBy::PageClosed),
    })
}

/// The cast's end of a film: its frames and its page's state go to the film's queue.
struct FilmSink(mpsc::UnboundedSender<Input>);

impl FrameSink for FilmSink {
    fn frame(&self, _stream: StreamId, frame: &Frame) -> bool {
        self.0.send(Input::Frame(frame.clone())).is_ok()
    }

    fn live(&self, _stream: StreamId, live: bool) -> bool {
        self.0.send(Input::Live(live)).is_ok()
    }
}

/// Every owner's film: the one that runs, or the one that ended and was not answered yet.
#[derive(Default)]
pub(crate) struct Films(Mutex<HashMap<PageOwner, Film>>);

impl Films {
    /// Refuses a second film of `owner`, naming the file of the one that runs.
    pub(crate) fn ensure_free(&self, owner: &PageOwner) -> Result<(), BrowserFailure> {
        match lock(&self.0).get(owner) {
            Some(film) if film.running() => Err(BrowserFailure::Failed(format!(
                "this page is already recording to {}: call record_stop first",
                film.path.display()
            ))),
            _ => Ok(()),
        }
    }

    /// Keeps `film` as `owner`'s. One that ended and was not answered is forgotten (its file
    /// is saved).
    pub(crate) fn keep(&self, owner: &PageOwner, film: Film) {
        lock(&self.0).insert(owner.clone(), film);
    }

    /// Starts filming `owner`'s page, which is open on `client`, into `params.path` (a file the
    /// host resolved).
    pub(crate) async fn start(
        &self,
        owner: &PageOwner,
        client: &CdpClient,
        casts: &Arc<Casts>,
        params: &RecordStartParams,
    ) -> Result<RecordStarted, BrowserFailure> {
        self.ensure_free(owner)?;
        let failed = |why: String| BrowserFailure::Failed(format!("could not record: {why}"));
        let encoder = PageEncoder::create(client).await.map_err(failed)?;
        let (queue, rx) = mpsc::unbounded_channel();
        let settings = CastSettings::new(FRAME_SIDE, FRAME_SIDE, Some(QUALITY))?;
        // The page of this call, resolved already: no workspace to check again.
        let watching =
            casts.watch_owner(owner.clone(), settings, Arc::new(FilmSink(queue.clone())));
        if !watching.live {
            let _ = queue.send(Input::Live(false));
        }
        let stream = watching.stream;
        let (acks, leaves) = (casts.clone(), casts.clone());
        let feed = Feed {
            rx,
            ack: Box::new(move |number| {
                acks.ack(stream, number);
            }),
            leave: Box::new(move || {
                leaves.stop(stream);
            }),
        };
        let film = Film::start(
            PathBuf::from(&params.path),
            Box::new(encoder),
            feed,
            Settings::default(),
        )
        .await
        .map_err(failed)?;
        self.keep(owner, film);
        Ok(RecordStarted {
            path: params.path.clone(),
        })
    }

    /// Stops `owner`'s film and saves it, or answers the one that ended by itself (once).
    pub(crate) async fn stop(&self, owner: &PageOwner) -> Result<Recorded, BrowserFailure> {
        let film = lock(&self.0).remove(owner).ok_or_else(|| {
            BrowserFailure::Failed("nothing is recorded: call record_start first".into())
        })?;
        film.stop(StoppedBy::Request)
            .await
            .map_err(BrowserFailure::Failed)
    }

    /// `owner`'s page is closed for good (its conversation ended): its film is saved and let go.
    pub(crate) async fn close(&self, owner: &PageOwner) {
        let film = lock(&self.0).remove(owner);
        if let Some(film) = film {
            let _ = film.stop(StoppedBy::PageClosed).await;
        }
    }
}

#[cfg(test)]
#[path = "record_busy_tests.rs"]
mod busy_tests;
#[cfg(test)]
#[path = "record_link_tests.rs"]
pub(crate) mod link_tests;
#[cfg(test)]
#[path = "record_tests.rs"]
mod tests;
