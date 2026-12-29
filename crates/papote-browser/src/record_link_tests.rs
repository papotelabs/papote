//! A film's files with a link planted at one of their names (the `.part`, the target, the copy
//! the target is replaced by, the folder), before the start or between the start and the stop:
//! nothing outside the workspace is created, emptied or written, and the film is saved where it
//! still can be. A link this machine cannot make for lack of a right (a file symlink on Windows
//! without Developer Mode) is skipped, saying so; a hard link and a junction need none.

use super::tests::{frame, quick, real, until};
use super::*;
use std::path::Path;

const SECRET: &[u8] = b"the person's own file";

/// The start of a WebM file as Chrome's recorder writes it (a `Segment` of unknown size, no
/// `Duration`), so the film is patched at the stop as a real one is.
const HEAD: &[u8] = &[
    0x1A, 0x45, 0xDF, 0xA3, 0x80, // EBML header, empty
    0x18, 0x53, 0x80, 0x67, 0x01, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF,
    0xFF, // Segment, unknown
    0x15, 0x49, 0xA9, 0x66, 0x87, 0x2A, 0xD7, 0xB1, 0x83, 0x0F, 0x42,
    0x40, // Info > TimecodeScale
    0x1F, 0x43, 0xB6, 0x75, 0x80, // Cluster
];

/// An encoder whose film is a small WebM ending with `end`.
struct Webm {
    takes: u32,
    finished: bool,
}

#[async_trait]
impl Encoder for Webm {
    async fn draw(&mut self, _jpeg: &str) -> Result<(), String> {
        Ok(())
    }

    async fn repeat(&mut self) -> Result<(), String> {
        Ok(())
    }

    async fn take(&mut self) -> Result<Taken, String> {
        self.takes += 1;
        let bytes = match (self.takes, std::mem::take(&mut self.finished)) {
            (1, _) => HEAD.to_vec(),
            (_, true) => b"end".to_vec(),
            _ => b"c".to_vec(),
        };
        Ok(Taken { bytes, more: false })
    }

    async fn finish(&mut self) -> Result<(), String> {
        self.finished = true;
        Ok(())
    }

    async fn close(&mut self) {}
}

/// A workspace's `videos/` folder, and beside the workspace a folder of the person's holding one
/// file.
struct Place {
    _dir: tempfile::TempDir,
    videos: PathBuf,
    outside: PathBuf,
    secret: PathBuf,
}

impl Place {
    fn new() -> Self {
        let dir = tempfile::tempdir().expect("a folder");
        let videos = real(&dir).join("ws").join("videos");
        std::fs::create_dir_all(&videos).expect("the workspace");
        let outside = real(&dir).join("outside");
        std::fs::create_dir(&outside).expect("the person's folder");
        let secret = outside.join("secret.txt");
        std::fs::write(&secret, SECRET).expect("the person's file");
        Self {
            _dir: dir,
            videos,
            outside,
            secret,
        }
    }

    fn path(&self) -> PathBuf {
        self.videos.join("a.webm")
    }

    fn name(&self, name: &str) -> PathBuf {
        self.videos.join(name)
    }

    /// Nothing outside changed: the person's folder holds its one file, as it was.
    fn untouched(&self, case: &str) {
        let names: Vec<_> = std::fs::read_dir(&self.outside)
            .expect("the person's folder")
            .map(|e| e.expect("an entry").file_name())
            .collect();
        assert_eq!(names, ["secret.txt"], "{case}: nothing is created outside");
        let kept = std::fs::read(&self.secret).expect("the person's file");
        assert_eq!(
            kept, SECRET,
            "{case}: the person's file is neither emptied nor written"
        );
    }

    /// The film is saved at its path: a file of its own, patched, whole.
    fn saved(&self, case: &str) {
        let path = self.path();
        let meta = std::fs::symlink_metadata(&path).expect("the saved film");
        assert!(meta.is_file(), "{case}: the film is a file, not a link");
        let bytes = std::fs::read(&path).expect("the saved film");
        assert!(
            bytes.starts_with(&HEAD[..5]),
            "{case}: the film's own bytes"
        );
        assert!(bytes.ends_with(b"end"), "{case}: the film is whole");
        assert!(
            bytes.windows(2).any(|w| w == [0x44, 0x89]),
            "{case}: its length is set"
        );
    }
}

/// How a link is planted.
#[derive(Debug, Clone, Copy)]
enum Kind {
    /// A hard link to the person's file.
    Hard,
    /// A symlink to the person's file.
    File,
    /// A symlink to a file of the person's folder that does not exist.
    Dangling,
    /// A symlink (a junction on Windows) to the person's folder.
    Folder,
}

#[cfg(unix)]
fn file_symlink(to: &Path, at: &Path) -> std::io::Result<()> {
    std::os::unix::fs::symlink(to, at)
}

#[cfg(windows)]
fn file_symlink(to: &Path, at: &Path) -> std::io::Result<()> {
    std::os::windows::fs::symlink_file(to, at)
}

/// A folder link at `at` that leads to `to`: a symlink, or a junction on Windows (no right
/// needed).
#[cfg(unix)]
pub(crate) fn folder_link(at: &Path, to: &Path) {
    std::os::unix::fs::symlink(to, at).expect("a folder symlink");
}

#[cfg(windows)]
pub(crate) fn folder_link(at: &Path, to: &Path) {
    let spec = papote_process::Spec::new("cmd").args([
        std::ffi::OsStr::new("/D"),
        "/C".as_ref(),
        "mklink".as_ref(),
        "/J".as_ref(),
        at.as_os_str(),
        to.as_os_str(),
    ]);
    let limits = papote_process::Limits {
        timeout: Duration::from_secs(20),
        max_output: 4096,
    };
    // Run on a thread of its own: the test runs within a runtime already.
    let done = std::thread::scope(|s| {
        s.spawn(|| {
            tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .expect("a runtime")
                .block_on(papote_process::run(&spec, limits))
        })
        .join()
        .expect("the thread")
    })
    .expect("cmd runs");
    assert!(done.status.is_some_and(|s| s.success()), "{done:?}");
}

/// Plants a link of `kind` at `at`; false, saying so, when this machine lacks the right.
fn plant(place: &Place, kind: Kind, at: &Path) -> bool {
    let made = match kind {
        Kind::Hard => std::fs::hard_link(&place.secret, at),
        Kind::File => file_symlink(&place.secret, at),
        Kind::Dangling => file_symlink(&place.outside.join("none.txt"), at),
        Kind::Folder => {
            folder_link(at, &place.outside);
            Ok(())
        }
    };
    match made {
        Ok(()) => true,
        // ERROR_PRIVILEGE_NOT_HELD: a symlink needs Developer Mode or an elevated process.
        Err(e) if cfg!(windows) && e.raw_os_error() == Some(1314) => {
            println!("skipped: a {kind:?} link at {}: {e}", at.display());
            false
        }
        Err(e) => panic!("a {kind:?} link at {}: {e}", at.display()),
    }
}

/// A running film of the place's path that drew a frame.
struct Shot {
    film: Film,
    _queue: mpsc::UnboundedSender<Input>,
}

/// Whether the head is in the file at `part`.
fn written(part: &Path) -> bool {
    std::fs::metadata(part).is_ok_and(|m| m.len() >= HEAD.len() as u64)
}

async fn shot(place: &Place) -> Result<Shot, String> {
    let (queue, rx) = mpsc::unbounded_channel();
    let acks = Arc::new(Mutex::new(0u32));
    let feed = Feed {
        rx,
        ack: {
            let acks = acks.clone();
            Box::new(move |_| *lock(&acks) += 1)
        },
        leave: Box::new(|| ()),
    };
    let film = Film::start(
        place.path(),
        Box::new(Webm {
            takes: 0,
            finished: false,
        }),
        feed,
        quick(),
    )
    .await?;
    queue.send(frame(1)).expect("queued");
    until(|| *lock(&acks) > 0).await;
    // The head is flushed to the `.part` (where the name leads, for the film of today).
    let part = place.name("a.webm.part");
    until(|| written(&part)).await;
    Ok(Shot {
        film,
        _queue: queue,
    })
}

impl Shot {
    async fn stop(self) -> Result<Recorded, String> {
        self.film.stop(StoppedBy::Request).await
    }
}

#[tokio::test]
async fn a_link_at_the_part_name_before_the_start_is_not_followed() {
    for kind in [Kind::Hard, Kind::Folder, Kind::File, Kind::Dangling] {
        let place = Place::new();
        let part = place.name("a.webm.part");
        if !plant(&place, kind, &part) {
            continue;
        }
        let case = format!("{kind:?} at the .part before the start");
        let shot = shot(&place).await.unwrap_or_else(|e| panic!("{case}: {e}"));
        shot.stop().await.unwrap_or_else(|e| panic!("{case}: {e}"));
        place.untouched(&case);
        place.saved(&case);
        assert!(
            std::fs::symlink_metadata(&part).is_err(),
            "{case}: no .part stays"
        );
    }
}

#[tokio::test]
async fn a_link_at_the_part_name_after_the_start_is_not_followed() {
    for kind in [Kind::Hard, Kind::Folder, Kind::File] {
        let place = Place::new();
        let case = format!("{kind:?} at the .part after the start");
        let shot = shot(&place).await.unwrap_or_else(|e| panic!("{case}: {e}"));
        let part = place.name("a.webm.part");
        std::fs::rename(&part, place.name("aside")).expect("the .part moves aside");
        if !plant(&place, kind, &part) {
            let _ = shot.stop().await;
            continue;
        }
        shot.stop().await.unwrap_or_else(|e| panic!("{case}: {e}"));
        place.untouched(&case);
        place.saved(&case);
    }
}

#[tokio::test]
async fn a_link_at_the_target_after_the_start_is_replaced_not_followed() {
    for kind in [Kind::Hard, Kind::Folder, Kind::File, Kind::Dangling] {
        let place = Place::new();
        let case = format!("{kind:?} at the target after the start");
        let shot = shot(&place).await.unwrap_or_else(|e| panic!("{case}: {e}"));
        if !plant(&place, kind, &place.path()) {
            let _ = shot.stop().await;
            continue;
        }
        shot.stop().await.unwrap_or_else(|e| panic!("{case}: {e}"));
        place.untouched(&case);
        place.saved(&case);
    }
}

#[tokio::test]
async fn a_link_at_the_saving_name_after_the_start_is_not_followed() {
    for kind in [Kind::Hard, Kind::Folder, Kind::File, Kind::Dangling] {
        let place = Place::new();
        let case = format!("{kind:?} at the .saving after the start");
        let shot = shot(&place).await.unwrap_or_else(|e| panic!("{case}: {e}"));
        if !plant(&place, kind, &place.name("a.webm.saving")) {
            let _ = shot.stop().await;
            continue;
        }
        shot.stop().await.unwrap_or_else(|e| panic!("{case}: {e}"));
        place.untouched(&case);
        place.saved(&case);
    }
}

#[tokio::test]
async fn a_folder_replaced_by_a_link_after_the_start_gets_nothing() {
    let place = Place::new();
    let shot = shot(&place).await.expect("a film");
    let moved = place.videos.with_file_name("videos-moved");
    if let Err(e) = std::fs::rename(&place.videos, &moved) {
        // Windows moves no folder that holds an open file, nor a folder on its way: the swap
        // cannot come while the `.part` is open, and the film is saved where it started.
        assert!(cfg!(windows), "only Windows keeps the folder in place: {e}");
        let ws = place.videos.parent().expect("the workspace");
        assert!(std::fs::rename(ws, ws.with_file_name("ws-moved")).is_err());
        shot.stop().await.expect("saved");
        place.saved("a folder held in place");
        place.untouched("a folder held in place");
        return;
    }
    folder_link(&place.videos, &place.outside);
    let why = shot.stop().await.expect_err("the way changed");
    assert!(why.contains("changed"), "{why}");
    place.untouched("the folder after the start");
    let kept = std::fs::read(moved.join("a.webm.part")).expect("what was filmed stays");
    assert!(kept.starts_with(&HEAD[..5]), "the film's own bytes");
}

/// A film of the place is refused for its folder, and nothing outside changed.
async fn refused(place: &Place, case: &str) {
    match shot(place).await {
        Ok(_) => panic!("{case}: a film started"),
        Err(why) => assert!(
            why.contains("not the one that was checked"),
            "{case}: {why}"
        ),
    }
    place.untouched(case);
}

#[tokio::test]
async fn a_link_on_the_way_after_the_host_checked_gets_nothing() {
    // At the folder: it moved, and a link to the person's folder took its place.
    let place = Place::new();
    std::fs::rename(&place.videos, place.videos.with_file_name("moved")).expect("moved");
    folder_link(&place.videos, &place.outside);
    refused(&place, "a link at the folder").await;

    // On its way: the workspace moved, and a link to a folder of the person's holding a
    // `videos` folder took its place.
    let place = Place::new();
    let ws = place.videos.parent().expect("the workspace").to_path_buf();
    let elsewhere = place.outside.with_file_name("elsewhere");
    std::fs::create_dir_all(elsewhere.join("videos")).expect("the person's folders");
    std::fs::rename(&ws, ws.with_file_name("ws-moved")).expect("moved");
    folder_link(&ws, &elsewhere);
    refused(&place, "a link on the way").await;
    let made = std::fs::read_dir(elsewhere.join("videos")).expect("the person's folder");
    assert_eq!(made.count(), 0, "nothing is made in the person's folder");
}

#[tokio::test]
async fn a_part_left_by_a_crash_does_not_block_the_next_film() {
    let place = Place::new();
    let part = place.name("a.webm.part");
    std::fs::write(&part, b"what a crash left").expect("an old .part");
    let shot = shot(&place).await.expect("a film");
    shot.stop().await.expect("saved");
    place.saved("a .part left by a crash");
    assert!(!part.exists(), "no .part stays");
}
