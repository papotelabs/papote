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
//! cut to a `.part` file, renamed to the target when the film ends. It ends on a request, at
//! the cap ([`MAX_RECORDING`]), or when its page closed and did not come back within
//! [`Settings::grace`] (an `open` that replaces the page closes it and opens another at once, and
//! the film follows the owner), and in each case saves what it holds. An ended film waits in
//! [`Films`] for the owner's `record_stop`, which answers it once.

use crate::client::CdpClient;
use crate::page::lock;
use crate::record_encoder::PageEncoder;
use crate::screencast::Casts;
use crate::webm_duration::patch_file;
use async_trait::async_trait;
use papote_core::plugin::browser::screencast::{
    CastSettings, Frame, FrameSink, Screencasts, StreamId,
};
use papote_core::plugin::browser::{
    BrowserFailure, MAX_RECORDING, PageOwner, RecordStartParams, RecordStarted, Recorded, StoppedBy,
};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::io::AsyncWriteExt;
use tokio::sync::{mpsc, oneshot};
use tokio::task::JoinHandle;
use tokio::time::{Instant, sleep_until};

/// The widest and tallest frame a recording asks of the cast.
const FRAME_SIDE: u32 = 1280;
/// The JPEG quality of a recording's frames.
const QUALITY: u8 = 60;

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

/// What turns frames into video.
#[async_trait]
pub(crate) trait Encoder: Send {
    /// Draws a frame, a JPEG in base64.
    async fn draw(&mut self, jpeg_base64: &str) -> Result<(), String>;
    /// Draws the last frame again.
    async fn repeat(&mut self) -> Result<(), String>;
    /// The video cut since the last call.
    async fn take(&mut self) -> Result<Vec<u8>, String>;
    /// Ends the video: what is left of it.
    async fn finish(&mut self) -> Result<Vec<u8>, String>;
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
    part: PathBuf,
    file: tokio::fs::File,
    encoder: Box<dyn Encoder>,
    feed: Feed,
    settings: Settings,
    stopped: oneshot::Receiver<StoppedBy>,
}

/// Why the loop of a film ended.
enum Ended {
    By(StoppedBy),
    Failed(String),
}

/// `path`'s file while it is written: beside it, with `.part` after its name.
fn part_of(path: &Path) -> PathBuf {
    let mut name = path.file_name().unwrap_or_default().to_owned();
    name.push(".part");
    path.with_file_name(name)
}

impl Film {
    /// Starts a film into `path`: its folder is made if need be and a `.part` file opened. When
    /// that fails, the encoder and the feed are let go.
    pub(crate) async fn start(
        path: PathBuf,
        mut encoder: Box<dyn Encoder>,
        feed: Feed,
        settings: Settings,
    ) -> Result<Self, String> {
        let part = part_of(&path);
        let opened = async {
            if let Some(parent) = path.parent() {
                tokio::fs::create_dir_all(parent).await?;
            }
            tokio::fs::File::create(&part).await
        };
        let file = match opened.await {
            Ok(file) => file,
            Err(e) => {
                encoder.close().await;
                (feed.leave)();
                return Err(format!("could not write {}: {e}", part.display()));
            }
        };
        let (stop, stopped) = oneshot::channel();
        let job = Job {
            path: path.clone(),
            part,
            file,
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

/// Appends `chunk` to the film's `.part` file, counting it in `bytes`.
async fn append(
    file: &mut tokio::fs::File,
    part: &Path,
    chunk: &[u8],
    bytes: &mut u64,
) -> Result<(), String> {
    file.write_all(chunk)
        .await
        .map_err(|e| format!("could not write {}: {e}", part.display()))?;
    *bytes += chunk.len() as u64;
    Ok(())
}

/// Runs a film until it ends, then saves it.
async fn film(job: Job) -> Result<Recorded, String> {
    let Job {
        path,
        part,
        mut file,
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
    let (mut frames, mut bytes) = (0u32, 0u64);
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
            got = rx.recv() => match got {
                None => break Ended::By(StoppedBy::PageClosed),
                Some(Input::Live(live)) => gap = (!live).then(|| Instant::now() + settings.grace),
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
                        Err(why) => break Ended::Failed(why),
                    }
                }
            },
            () = sleep_until(timer) => {
                let now = Instant::now();
                if gap.is_some_and(|at| at <= now) {
                    break Ended::By(StoppedBy::PageClosed);
                }
                if now >= next_flush {
                    next_flush = now + settings.flush;
                    let taken = match encoder.take().await {
                        Ok(chunk) => append(&mut file, &part, &chunk, &mut bytes).await,
                        Err(why) => Err(why),
                    };
                    if let Err(why) = taken {
                        break Ended::Failed(why);
                    }
                }
                if now >= next_repeat && frames > 0 {
                    next_repeat = now + settings.repeat;
                    if let Err(why) = encoder.repeat().await {
                        break Ended::Failed(why);
                    }
                }
            }
        }
    };
    let elapsed = started.elapsed().min(settings.cap);
    leave();
    let (by, failure) = match ended {
        Ended::By(by) => (Some(by), None),
        Ended::Failed(why) => (None, Some(why)),
    };
    let mut failure = failure;
    if by.is_some() {
        let rest = match encoder.finish().await {
            Ok(rest) => append(&mut file, &part, &rest, &mut bytes).await,
            Err(why) => Err(why),
        };
        failure = rest.err();
    }
    encoder.close().await;
    if let Err(why) = file.flush().await {
        failure.get_or_insert(format!("could not write {}: {why}", part.display()));
    }
    drop(file);
    if frames == 0 || bytes == 0 {
        let _ = tokio::fs::remove_file(&part).await;
        return Err(failure.unwrap_or_else(|| {
            "nothing was filmed: the page sent no frame to the recording".into()
        }));
    }
    let duration_ms = u32::try_from(elapsed.as_millis()).unwrap_or(u32::MAX);
    // The encoder writes no length: set it. When that fails the file is saved as it is.
    match patch_file(&part, &path, duration_ms).await {
        Ok(size) => bytes = size,
        Err(_) => tokio::fs::rename(&part, &path)
            .await
            .map_err(|e| format!("could not save {}: {e}", path.display()))?,
    }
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
        let watching = casts.watch(owner.clone(), settings, Arc::new(FilmSink(queue.clone())))?;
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
#[path = "record_tests.rs"]
mod tests;
