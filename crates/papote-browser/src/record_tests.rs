//! A film and the owners' films, with a fake encoder and a hand-fed page: the state machine
//! (a second film refused, a stop with nothing recorded, the cap, a page that closed, a film
//! that ended by itself answered once). Times are short settings, waited for by their effect.

use super::*;
use papote_core::ids::ConversationId;
use papote_core::plugin::browser::screencast::FrameMeta;
use std::sync::atomic::{AtomicBool, Ordering};

pub(super) type Log = Arc<Mutex<Vec<String>>>;

pub(super) struct Fake {
    pub(super) log: Log,
    pub(super) fail_draw: bool,
    /// The video's last chunk, cut when it is finished and not taken yet.
    pub(super) last: Option<Vec<u8>>,
}

/// An encoder that cuts `c` for each take and `end` at the finish.
pub(super) fn fake(log: Log, fail_draw: bool) -> Fake {
    Fake {
        log,
        fail_draw,
        last: None,
    }
}

#[async_trait]
impl Encoder for Fake {
    async fn draw(&mut self, _jpeg: &str) -> Result<(), String> {
        if self.fail_draw {
            return Err("the encoder broke".into());
        }
        lock(&self.log).push("draw".into());
        Ok(())
    }

    async fn repeat(&mut self) -> Result<(), String> {
        lock(&self.log).push("repeat".into());
        Ok(())
    }

    async fn take(&mut self) -> Result<Taken, String> {
        let bytes = match self.last.as_mut() {
            Some(last) => std::mem::take(last),
            None => b"c".to_vec(),
        };
        Ok(Taken { bytes, more: false })
    }

    async fn finish(&mut self) -> Result<(), String> {
        self.last = Some(b"end".to_vec());
        Ok(())
    }

    async fn close(&mut self) {
        lock(&self.log).push("close".into());
    }
}

pub(super) fn quick() -> Settings {
    Settings {
        cap: Duration::from_secs(30),
        interval: Duration::from_millis(5),
        repeat: Duration::from_millis(20),
        flush: Duration::from_millis(20),
        grace: Duration::from_millis(60),
    }
}

struct Rig {
    film: Film,
    queue: mpsc::UnboundedSender<Input>,
    acks: Arc<Mutex<Vec<(u64, Instant)>>>,
    left: Arc<AtomicBool>,
    log: Log,
    path: PathBuf,
    _dir: tempfile::TempDir,
}

/// `dir`'s real path, as the host sends a film's file: a temporary folder may be reached by a
/// link (`/var` on macOS) or a short name (Windows).
pub(super) fn real(dir: &tempfile::TempDir) -> PathBuf {
    dir.path().canonicalize().expect("a real path")
}

/// The folder a film is saved in, made as the host makes it.
fn made(dir: &tempfile::TempDir) -> PathBuf {
    let videos = real(dir).join("videos");
    std::fs::create_dir(&videos).expect("the folder, which the host makes");
    videos
}

async fn rig(settings: Settings, fail_draw: bool) -> Rig {
    let dir = tempfile::tempdir().expect("a folder");
    let path = made(&dir).join("a.webm");
    let (queue, rx) = mpsc::unbounded_channel();
    let acks = Arc::new(Mutex::new(Vec::new()));
    let left = Arc::new(AtomicBool::new(false));
    let log = Log::default();
    let feed = Feed {
        rx,
        ack: {
            let acks = acks.clone();
            Box::new(move |n| lock(&acks).push((n, Instant::now())))
        },
        leave: {
            let left = left.clone();
            Box::new(move || left.store(true, Ordering::SeqCst))
        },
    };
    let encoder = Box::new(fake(log.clone(), fail_draw));
    let film = Film::start(path.clone(), encoder, feed, settings)
        .await
        .expect("a film");
    Rig {
        film,
        queue,
        acks,
        left,
        log,
        path,
        _dir: dir,
    }
}

pub(super) fn frame(number: u64) -> Input {
    Input::Frame(Frame {
        number,
        data: Arc::from("AAAA"),
        meta: FrameMeta::default(),
    })
}

/// Waits until `done` holds.
pub(super) async fn until(mut done: impl FnMut() -> bool) {
    tokio::time::timeout(Duration::from_secs(10), async {
        while !done() {
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    })
    .await
    .expect("the condition came");
}

fn owner(n: u8) -> PageOwner {
    PageOwner::Conversation(
        ConversationId::parse(&format!("c_01HZX3K9Q4M7T2B8C5D6E7F8G{n}")).expect("an id"),
    )
}

#[tokio::test]
async fn a_stop_saves_what_was_drawn_through_a_part_file() {
    let rig = rig(quick(), false).await;
    assert!(rig.path.with_file_name("a.webm.part").exists());
    assert!(!rig.path.exists(), "the target comes at the end");
    rig.queue.send(frame(1)).expect("queued");
    rig.queue.send(frame(2)).expect("queued");
    until(|| lock(&rig.acks).len() == 2).await;
    let recorded = rig.film.stop(StoppedBy::Request).await.expect("saved");
    assert_eq!(recorded.stopped_by, StoppedBy::Request);
    assert_eq!(recorded.frames, 2);
    let saved = std::fs::read(&rig.path).expect("the file");
    assert_eq!(saved.len() as u64, recorded.bytes);
    assert!(saved.ends_with(b"end"), "the encoder's last chunk is kept");
    assert!(!rig.path.with_file_name("a.webm.part").exists());
    assert_eq!(recorded.path, rig.path.to_string_lossy());
    assert!(rig.left.load(Ordering::SeqCst), "the cast is left");
    assert_eq!(lock(&rig.log).last().map(String::as_str), Some("close"));
}

#[tokio::test]
async fn the_cap_ends_the_film_which_saves_itself() {
    let settings = Settings {
        cap: Duration::from_millis(120),
        ..quick()
    };
    let rig = rig(settings, false).await;
    rig.queue.send(frame(1)).expect("queued");
    until(|| !rig.film.running()).await;
    assert!(rig.path.exists(), "saved before anyone asked");
    let recorded = rig.film.stop(StoppedBy::Request).await.expect("answered");
    assert_eq!(recorded.stopped_by, StoppedBy::Cap);
    assert!(recorded.duration_ms <= 120, "{}", recorded.duration_ms);
}

#[tokio::test]
async fn a_page_that_stays_closed_ends_the_film_saved() {
    let rig = rig(quick(), false).await;
    rig.queue.send(frame(1)).expect("queued");
    until(|| !lock(&rig.acks).is_empty()).await;
    rig.queue.send(Input::Live(false)).expect("queued");
    until(|| !rig.film.running()).await;
    let recorded = rig.film.stop(StoppedBy::Request).await.expect("answered");
    assert_eq!(recorded.stopped_by, StoppedBy::PageClosed);
    assert!(rig.path.exists());
}

#[tokio::test]
async fn a_page_that_comes_back_in_time_is_followed() {
    let rig = rig(quick(), false).await;
    rig.queue.send(frame(1)).expect("queued");
    rig.queue.send(Input::Live(false)).expect("queued");
    rig.queue.send(Input::Live(true)).expect("queued");
    rig.queue.send(frame(2)).expect("queued");
    until(|| lock(&rig.acks).len() == 2).await;
    // Well past the grace: a film that took the gap for the end would have ended by now.
    tokio::time::sleep(quick().grace * 3).await;
    assert!(rig.film.running());
    let recorded = rig.film.stop(StoppedBy::Request).await.expect("saved");
    assert_eq!(
        (recorded.stopped_by, recorded.frames),
        (StoppedBy::Request, 2)
    );
}

#[tokio::test]
async fn a_cast_that_lets_the_film_go_ends_it_saved() {
    let rig = rig(quick(), false).await;
    rig.queue.send(frame(1)).expect("queued");
    until(|| !lock(&rig.acks).is_empty()).await;
    let Rig {
        film, queue, path, ..
    } = rig;
    drop(queue);
    until(|| !film.running()).await;
    let recorded = film.stop(StoppedBy::Request).await.expect("answered");
    assert_eq!(recorded.stopped_by, StoppedBy::PageClosed);
    assert!(path.exists());
}

#[tokio::test]
async fn frames_are_drawn_no_faster_than_the_interval() {
    let settings = Settings {
        interval: Duration::from_millis(60),
        ..quick()
    };
    let rig = rig(settings, false).await;
    for n in 1..=4 {
        rig.queue.send(frame(n)).expect("queued");
    }
    until(|| lock(&rig.acks).len() == 4).await;
    let acks = lock(&rig.acks).clone();
    let span = acks[3].1 - acks[0].1;
    assert!(span >= Duration::from_millis(150), "{span:?}");
    assert_eq!(acks.iter().map(|a| a.0).collect::<Vec<_>>(), [1, 2, 3, 4]);
    rig.film.stop(StoppedBy::Request).await.expect("saved");
}

#[tokio::test]
async fn a_page_that_does_not_change_is_drawn_again() {
    let rig = rig(quick(), false).await;
    rig.queue.send(frame(1)).expect("queued");
    until(|| lock(&rig.log).iter().any(|l| l == "repeat")).await;
    rig.film.stop(StoppedBy::Request).await.expect("saved");
}

#[tokio::test]
async fn a_film_that_drew_nothing_saves_no_file() {
    let rig = rig(quick(), false).await;
    let why = rig.film.stop(StoppedBy::Request).await.expect_err("empty");
    assert!(why.contains("nothing was filmed"), "{why}");
    assert!(!rig.path.exists());
    assert!(!rig.path.with_file_name("a.webm.part").exists());
}

#[tokio::test]
async fn an_encoder_that_fails_ends_the_film_with_its_reason() {
    let rig = rig(quick(), true).await;
    rig.queue.send(frame(1)).expect("queued");
    until(|| !rig.film.running()).await;
    let why = rig.film.stop(StoppedBy::Request).await.expect_err("failed");
    assert!(why.contains("the encoder broke"), "{why}");
    assert!(rig.left.load(Ordering::SeqCst));
    assert_eq!(lock(&rig.log).last().map(String::as_str), Some("close"));
}

#[tokio::test]
async fn a_saved_film_replaces_the_file_that_was_there() {
    let rig = rig(quick(), false).await;
    std::fs::write(&rig.path, b"an older video").expect("an old file");
    rig.queue.send(frame(1)).expect("queued");
    until(|| !lock(&rig.acks).is_empty()).await;
    rig.film.stop(StoppedBy::Request).await.expect("saved");
    let saved = std::fs::read(&rig.path).expect("the file");
    assert!(!saved.starts_with(b"an older"), "replaced whole");
}

#[tokio::test]
async fn a_second_film_of_a_page_is_refused_naming_the_first() {
    let films = Films::default();
    let one = rig(quick(), false).await;
    let path = one.path.clone();
    films.keep(&owner(1), one.film);
    let why = films
        .ensure_free(&owner(1))
        .expect_err("recording")
        .to_string();
    assert!(why.contains(&*path.to_string_lossy()), "{why}");
    assert!(films.ensure_free(&owner(2)).is_ok(), "another page is free");
}

#[tokio::test]
async fn stopping_with_nothing_recorded_says_so() {
    let films = Films::default();
    let why = films.stop(&owner(1)).await.expect_err("nothing");
    assert!(why.to_string().contains("nothing is recorded"), "{why}");
}

#[tokio::test]
async fn a_film_that_ended_by_itself_is_answered_once() {
    let films = Films::default();
    let settings = Settings {
        cap: Duration::from_millis(80),
        ..quick()
    };
    let one = rig(settings, false).await;
    one.queue.send(frame(1)).expect("queued");
    until(|| !one.film.running()).await;
    films.keep(&owner(1), one.film);
    assert!(
        films.ensure_free(&owner(1)).is_ok(),
        "an ended film blocks nothing"
    );
    let recorded = films.stop(&owner(1)).await.expect("the finished film");
    assert_eq!(recorded.stopped_by, StoppedBy::Cap);
    assert!(
        films.stop(&owner(1)).await.is_err(),
        "forgotten once answered"
    );
}

#[tokio::test]
async fn closing_a_page_saves_its_film() {
    let films = Films::default();
    let one = rig(quick(), false).await;
    one.queue.send(frame(1)).expect("queued");
    until(|| !lock(&one.acks).is_empty()).await;
    films.keep(&owner(1), one.film);
    films.close(&owner(1)).await;
    assert!(one.path.exists(), "saved at the close");
    assert!(films.stop(&owner(1)).await.is_err(), "nothing is kept");
}
