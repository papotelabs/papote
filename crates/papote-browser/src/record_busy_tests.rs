//! A film of a page that never stops repainting: as the cast does, each acknowledgement hands
//! the next frame over at once, so a frame is always waiting when the loop turns. The flush to
//! the `.part`, the grace of a closed page, the cap and a stop must still come.

use super::tests::{Log, fake, frame, quick, real, until};
use super::*;
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};

/// An encoder that holds `held` bytes of video at the finish, as minutes of a busy page would
/// be, and gives each take a chunk of `chunk` bytes until then; its `fail_at`th take fails, its
/// `break_at`th drawing too, and each take takes `slow` to answer. Its log has the size of each
/// take.
struct Big {
    held: usize,
    chunk: usize,
    finished: bool,
    takes: u32,
    fail_at: Option<u32>,
    draws: u32,
    break_at: Option<u32>,
    slow: Option<Duration>,
    log: Arc<Mutex<Vec<usize>>>,
}

#[async_trait]
impl Encoder for Big {
    async fn draw(&mut self, _jpeg: &str) -> Result<(), String> {
        self.draws += 1;
        if self.break_at == Some(self.draws) {
            return Err("the drawing broke".into());
        }
        Ok(())
    }

    async fn repeat(&mut self) -> Result<(), String> {
        Ok(())
    }

    async fn take(&mut self) -> Result<Taken, String> {
        self.takes += 1;
        if let Some(slow) = self.slow {
            tokio::time::sleep(slow).await;
        }
        if self.fail_at == Some(self.takes) {
            return Err("the encoder page did not answer in time".into());
        }
        let size = if self.finished {
            let size = self.held.min(TAKE_MAX);
            self.held -= size;
            size
        } else {
            self.chunk
        };
        lock(&self.log).push(size);
        Ok(Taken {
            bytes: vec![7; size],
            more: self.finished && self.held > 0,
        })
    }

    async fn finish(&mut self) -> Result<(), String> {
        self.finished = true;
        Ok(())
    }

    async fn close(&mut self) {}
}

type Sizes = Arc<Mutex<Vec<usize>>>;

fn big(held: usize, fail_at: Option<u32>, slow: Option<Duration>) -> (Box<Big>, Sizes) {
    let log = Sizes::default();
    let encoder = Big {
        held,
        chunk: 3,
        finished: false,
        takes: 0,
        fail_at,
        draws: 0,
        break_at: None,
        slow,
        log: log.clone(),
    };
    (Box::new(encoder), log)
}

struct Busy {
    film: Film,
    queue: mpsc::UnboundedSender<Input>,
    acked: Arc<AtomicU64>,
    path: PathBuf,
    part: PathBuf,
    _dir: tempfile::TempDir,
}

/// A film whose page sends its next frame within each acknowledgement.
async fn busy(settings: Settings, encoder: Box<dyn Encoder>) -> Busy {
    let dir = tempfile::tempdir().expect("a folder");
    let path = real(&dir).join("a.webm");
    let (queue, rx) = mpsc::unbounded_channel();
    let acked = Arc::new(AtomicU64::new(0));
    let feed = Feed {
        rx,
        ack: {
            let (queue, acked) = (queue.clone(), acked.clone());
            Box::new(move |n| {
                acked.store(n, Ordering::SeqCst);
                let _ = queue.send(frame(n + 1));
            })
        },
        leave: Box::new(|| ()),
    };
    let film = Film::start(path.clone(), encoder, feed, settings)
        .await
        .expect("a film");
    queue.send(frame(1)).expect("queued");
    Busy {
        film,
        queue,
        acked,
        part: path.with_file_name("a.webm.part"),
        path,
        _dir: dir,
    }
}

fn quiet() -> Box<dyn Encoder> {
    Box::new(fake(Log::default(), false))
}

fn written(part: &Path) -> u64 {
    std::fs::metadata(part).map_or(0, |m| m.len())
}

#[tokio::test]
async fn a_page_that_never_stops_repainting_is_written_while_it_is_filmed() {
    let rig = busy(quick(), quiet()).await;
    // Three flushes of the fake encoder, each one byte.
    until(|| written(&rig.part) >= 3).await;
    assert!(rig.film.running(), "still filming");
    let recorded = rig.film.stop(StoppedBy::Request).await.expect("saved");
    assert_eq!(recorded.stopped_by, StoppedBy::Request);
    assert!(recorded.frames > 3, "{} frames", recorded.frames);
}

#[tokio::test]
async fn a_busy_page_that_closed_ends_the_film_after_its_grace() {
    let rig = busy(quick(), quiet()).await;
    until(|| rig.acked.load(Ordering::SeqCst) > 2).await;
    rig.queue.send(Input::Live(false)).expect("queued");
    until(|| !rig.film.running()).await;
    let recorded = rig.film.stop(StoppedBy::Request).await.expect("saved");
    assert_eq!(recorded.stopped_by, StoppedBy::PageClosed);
}

#[tokio::test]
async fn a_busy_film_still_stops_and_meets_its_cap() {
    let rig = busy(quick(), quiet()).await;
    until(|| rig.acked.load(Ordering::SeqCst) > 2).await;
    let recorded = rig.film.stop(StoppedBy::Request).await.expect("saved");
    assert_eq!(recorded.stopped_by, StoppedBy::Request);

    let capped = Settings {
        cap: Duration::from_millis(150),
        ..quick()
    };
    let rig = busy(capped, quiet()).await;
    until(|| !rig.film.running()).await;
    let recorded = rig.film.stop(StoppedBy::Request).await.expect("saved");
    assert_eq!(recorded.stopped_by, StoppedBy::Cap);
}

#[tokio::test]
async fn a_large_film_is_drained_in_bounded_takes_at_the_stop() {
    let (encoder, log) = big(3 * TAKE_MAX + 11, None, None);
    let rig = busy(quick(), encoder).await;
    until(|| written(&rig.part) >= 3).await;
    let recorded = rig.film.stop(StoppedBy::Request).await.expect("saved");
    let takes = lock(&log).clone();
    assert!(takes.iter().all(|&n| n <= TAKE_MAX), "{takes:?}");
    assert_eq!(takes.iter().filter(|&&n| n == TAKE_MAX).count(), 3);
    assert_eq!(
        recorded.bytes,
        takes.iter().sum::<usize>() as u64,
        "all of it"
    );
    let saved = std::fs::metadata(&rig.path).expect("saved").len();
    assert_eq!(saved, recorded.bytes);
}

#[tokio::test]
async fn a_failed_flush_keeps_what_was_written_before() {
    let (encoder, _log) = big(0, Some(4), None);
    let rig = busy(quick(), encoder).await;
    until(|| !rig.film.running()).await;
    let why = rig.film.stop(StoppedBy::Request).await.expect_err("failed");
    assert!(why.contains("did not answer in time"), "{why}");
    assert!(why.contains("is saved at"), "{why}");
    // The three takes before, of three bytes each.
    assert_eq!(std::fs::read(&rig.path).expect("saved"), vec![7; 9]);
}

#[tokio::test]
async fn a_slow_flush_loses_nothing() {
    let slow = Some(quick().flush * 3);
    let (encoder, log) = big(5, None, slow);
    let rig = busy(quick(), encoder).await;
    until(|| written(&rig.part) >= 6).await;
    let recorded = rig.film.stop(StoppedBy::Request).await.expect("saved");
    let takes = lock(&log).clone();
    assert_eq!(
        recorded.bytes,
        takes.iter().sum::<usize>() as u64,
        "{takes:?}"
    );
}

/// On paused time: each take outlasts the flush period, so each flush is due again before the
/// last ends. The frames still have their turn, and the flushes still come.
#[tokio::test(start_paused = true)]
async fn flushes_slower_than_their_period_leave_the_frames_their_turn() {
    let (encoder, _log) = big(0, None, Some(quick().flush * 3));
    let rig = busy(quick(), encoder).await;
    let (mut drawn, mut bytes) = (0, 0);
    for _ in 0..3 {
        until(|| rig.acked.load(Ordering::SeqCst) > drawn + 3 && written(&rig.part) > bytes).await;
        (drawn, bytes) = (rig.acked.load(Ordering::SeqCst), written(&rig.part));
    }
    rig.film.stop(StoppedBy::Request).await.expect("saved");
}

#[tokio::test]
async fn a_failed_drawing_still_saves_what_the_encoder_holds() {
    let (mut encoder, log) = big(5, None, None);
    encoder.break_at = Some(3);
    let rig = busy(quick(), encoder).await;
    until(|| !rig.film.running()).await;
    let why = rig.film.stop(StoppedBy::Request).await.expect_err("failed");
    assert!(why.contains("the drawing broke"), "{why}");
    assert!(why.contains("is saved at"), "{why}");
    let takes = lock(&log).clone();
    assert_eq!(
        takes.last(),
        Some(&5),
        "the held bytes are taken: {takes:?}"
    );
    let saved = std::fs::read(&rig.path).expect("saved");
    assert_eq!(saved.len(), takes.iter().sum::<usize>(), "{takes:?}");
}
