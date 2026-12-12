//! `papote.log`: what **Open logs** opens. The boot screen's lines and everything the server
//! writes on stderr, each line stamped with the local time and its source:
//!
//! ```text
//! 2026-11-17 09:41:03.020  plugins    files 1.4.0 found (2 ms)
//! 2026-11-17 09:41:03.031  stderr     papote-server: plugin files 1.4.0 found (2 ms) in C:\…
//! ```
//!
//! Written by a thread of its own through a bounded channel, so no async task ever waits on
//! the disk: a line that finds the channel full is dropped. Bounded on disk too: a file over
//! [`ROTATE_AT`] at start becomes `papote.old.log` (replacing the previous one), and one
//! session writes at most [`SESSION_CAP`] bytes, then one line saying so. Neither the token
//! nor the API key is ever in it: the app logs neither, and the server never logs them.

use std::fs::{self, File, OpenOptions};
use std::io::{BufWriter, Write};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, SyncSender, TryRecvError, TrySendError, sync_channel};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

/// A file at least this big at start is moved aside.
pub const ROTATE_AT: u64 = 4 * 1024 * 1024;

/// The most bytes one session writes.
pub const SESSION_CAP: u64 = 16 * 1024 * 1024;

/// The longest line written, in characters; the rest is cut.
pub const MAX_LINE_CHARS: usize = 4000;

/// Lines waiting for the writer thread at most.
const QUEUE: usize = 2048;

/// The file's name in the log folder.
pub const FILE_NAME: &str = "papote.log";

/// What the writer thread is sent.
enum Entry {
    Line(String),
    /// Answered once every entry before it is written and flushed.
    Flush(SyncSender<()>),
}

/// A handle on the log file; cloning it shares the writer.
#[derive(Clone)]
pub struct LogFile {
    tx: SyncSender<Entry>,
    path: PathBuf,
}

impl LogFile {
    /// Opens (creating it and its folder) `path` for appending, moving a big one aside first,
    /// and starts the writer thread. A big file that cannot be moved aside (`papote.old.log`
    /// held open by another program) is appended to, its first new line saying why: a log
    /// [`SESSION_CAP`] longer beats none.
    pub fn open(path: &Path) -> std::io::Result<Self> {
        if let Some(dir) = path.parent() {
            fs::create_dir_all(dir)?;
        }
        let mut not_rotated = None;
        if fs::metadata(path).is_ok_and(|m| m.len() >= ROTATE_AT) {
            let old = path.with_extension("old.log");
            not_rotated = fs::rename(path, &old).err().map(|e| {
                format!(
                    "papote-app: this log could not be moved aside to {} ({e}); appending to it",
                    old.display()
                )
            });
        }
        let file = OpenOptions::new().create(true).append(true).open(path)?;
        let (tx, rx) = sync_channel(QUEUE);
        std::thread::Builder::new()
            .name("papote-log".into())
            .spawn(move || write_lines(file, rx))?;
        let log = Self {
            tx,
            path: path.to_owned(),
        };
        if let Some(why) = not_rotated {
            log.write(now_ms(), "app", &why);
        }
        Ok(log)
    }

    /// The file's path.
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Adds a line stamped `at_ms` (milliseconds since the Unix epoch, shown in local time)
    /// from `source`. Never waits: dropped if the writer is behind.
    pub fn write(&self, at_ms: u64, source: &str, text: &str) {
        let _ = self
            .tx
            .try_send(Entry::Line(format_line(at_ms, source, text)));
    }

    /// Waits, at most `timeout`, until every line added before the call is written and
    /// flushed, so the lines said just before the process ends are not lost. Returns whether
    /// they were.
    pub fn flush(&self, timeout: Duration) -> bool {
        let deadline = Instant::now() + timeout;
        let (ack_tx, ack_rx) = sync_channel(1);
        let mut entry = Entry::Flush(ack_tx);
        loop {
            match self.tx.try_send(entry) {
                Ok(()) => break,
                Err(TrySendError::Full(back)) if Instant::now() < deadline => {
                    entry = back;
                    std::thread::sleep(Duration::from_millis(5));
                }
                Err(_) => return false,
            }
        }
        ack_rx
            .recv_timeout(deadline.saturating_duration_since(Instant::now()))
            .is_ok()
    }
}

/// Milliseconds since the Unix epoch (0 if the clock is before it).
pub fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| u64::try_from(d.as_millis()).unwrap_or(u64::MAX))
        .unwrap_or(0)
}

/// One line of the file, without its end of line.
pub fn format_line(at_ms: u64, source: &str, text: &str) -> String {
    format!("{}  {source:<9}  {}", local_time(at_ms), one_line(text))
}

/// `at_ms` as local `YYYY-MM-DD HH:MM:SS.mmm`, or in UTC with a `Z` when the time zone is
/// unknown.
fn local_time(at_ms: u64) -> String {
    let Ok(stamp) = i64::try_from(at_ms).map(jiff::Timestamp::from_millisecond) else {
        return at_ms.to_string();
    };
    let Ok(stamp) = stamp else {
        return at_ms.to_string();
    };
    match jiff::tz::TimeZone::try_system() {
        Ok(tz) => stamp
            .to_zoned(tz)
            .strftime("%Y-%m-%d %H:%M:%S%.3f")
            .to_string(),
        Err(_) => stamp.strftime("%Y-%m-%d %H:%M:%S%.3fZ").to_string(),
    }
}

/// `text` on one line: controls (escape sequences, line breaks) become spaces, cut to
/// [`MAX_LINE_CHARS`].
fn one_line(text: &str) -> String {
    let mut out: String = text
        .trim_end()
        .chars()
        .take(MAX_LINE_CHARS)
        .map(|c| if c.is_control() && c != '\t' { ' ' } else { c })
        .collect();
    if text.trim_end().chars().nth(MAX_LINE_CHARS).is_some() {
        out.push('…');
    }
    out
}

/// The writer thread: writes each line, flushing whenever the queue is empty or a flush is
/// asked, until every handle is gone. Errors stop it quietly: the log is never a reason for
/// Papote to fail.
fn write_lines(file: File, rx: Receiver<Entry>) {
    let mut writer = Session::new(BufWriter::new(file));
    while let Ok(entry) = rx.recv() {
        match writer.batch(entry, &rx) {
            Ok(true) => {}
            Ok(false) | Err(_) => return,
        }
    }
}

/// What the writer thread writes to, and how much it wrote this session.
struct Session<W: Write> {
    out: W,
    written: u64,
    /// Past [`SESSION_CAP`]: lines are dropped, the last one written said so.
    capped: bool,
}

impl<W: Write> Session<W> {
    fn new(out: W) -> Self {
        Self {
            out,
            written: 0,
            capped: false,
        }
    }

    /// Writes `first` and every entry already queued after it, then flushes. `Ok(false)` once
    /// every handle is gone (what was queued flushed first).
    fn batch(&mut self, first: Entry, rx: &Receiver<Entry>) -> std::io::Result<bool> {
        let mut entry = first;
        loop {
            self.take(entry)?;
            match rx.try_recv() {
                Ok(next) => entry = next,
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => {
                    let _ = self.out.flush();
                    return Ok(false);
                }
            }
        }
        self.out.flush()?;
        Ok(true)
    }

    /// One entry: a line, unless the session is capped; or a flush, then its answer.
    fn take(&mut self, entry: Entry) -> std::io::Result<()> {
        match entry {
            Entry::Line(_) if self.capped => Ok(()),
            Entry::Line(line) => self.line(line),
            Entry::Flush(ack) => {
                self.out.flush()?;
                let _ = ack.try_send(());
                Ok(())
            }
        }
    }

    /// Writes `line`, or, when it would pass [`SESSION_CAP`], the line saying the log is full.
    fn line(&mut self, mut line: String) -> std::io::Result<()> {
        if self.written + line.len() as u64 + 1 > SESSION_CAP {
            self.capped = true;
            line = "log full for this session: later lines are not written".into();
        }
        writeln!(self.out, "{line}")?;
        self.written += line.len() as u64 + 1;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read_when(path: &Path, lines: usize) -> String {
        for _ in 0..200 {
            let text = fs::read_to_string(path).unwrap_or_default();
            if text.lines().count() >= lines {
                return text;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        panic!("the log never got {lines} lines");
    }

    #[test]
    fn writes_stamped_lines_and_appends() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("logs").join(FILE_NAME);
        let log = LogFile::open(&path).unwrap();
        log.write(1_700_000_000_123, "plugins", "files 1.4.0 found (2 ms)");
        let text = read_when(&path, 1);
        let line = text.lines().next().unwrap();
        assert!(
            line.ends_with("  plugins    files 1.4.0 found (2 ms)"),
            "{line}"
        );
        assert!(line.contains(".123"), "{line}");
        drop(log);
        let again = LogFile::open(&path).unwrap();
        again.write(1_700_000_000_124, "app", "second");
        assert_eq!(read_when(&path, 2).lines().count(), 2);
    }

    #[test]
    fn flush_returns_once_earlier_lines_are_on_disk() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(FILE_NAME);
        let log = LogFile::open(&path).unwrap();
        for i in 0..500 {
            log.write(0, "app", &format!("line {i}"));
        }
        assert!(log.flush(Duration::from_secs(1)));
        let text = fs::read_to_string(&path).unwrap();
        assert_eq!(text.lines().count(), 500);
        assert!(text.lines().last().unwrap().ends_with("line 499"));
    }

    #[test]
    fn hostile_text_stays_on_one_line() {
        let line = format_line(0, "stderr", "a\nb\r\u{1b}[2Jc\u{0}");
        assert!(!line.contains(['\n', '\r', '\u{1b}', '\u{0}']), "{line:?}");
        let long = format_line(0, "stderr", &"x".repeat(MAX_LINE_CHARS * 3));
        assert!(long.chars().count() < MAX_LINE_CHARS + 40);
        assert!(long.ends_with('…'));
    }

    #[test]
    fn a_big_file_is_moved_aside() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(FILE_NAME);
        fs::write(&path, vec![b'x'; ROTATE_AT as usize]).unwrap();
        let log = LogFile::open(&path).unwrap();
        log.write(0, "app", "fresh");
        assert_eq!(read_when(&path, 1).lines().count(), 1);
        let old = dir.path().join("papote.old.log");
        assert_eq!(fs::metadata(old).unwrap().len(), ROTATE_AT);
    }

    #[test]
    fn a_big_file_that_cannot_be_moved_aside_is_appended_to() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(FILE_NAME);
        fs::write(&path, vec![b'x'; ROTATE_AT as usize]).unwrap();
        // `papote.old.log` held by something the rename cannot replace: a folder with a file.
        let old = dir.path().join("papote.old.log");
        fs::create_dir(&old).unwrap();
        fs::write(old.join("held"), "x").unwrap();
        let log = LogFile::open(&path).expect("a log, though not rotated");
        log.write(0, "app", "still logged");
        assert!(log.flush(Duration::from_secs(5)));
        let text = fs::read_to_string(&path).unwrap();
        assert!(text.starts_with("xxx"), "appended to, not replaced");
        assert!(
            text.contains("could not be moved aside"),
            "says why it is big"
        );
        assert!(
            text.ends_with("still logged\n"),
            "{}",
            &text[text.len() - 200..]
        );
    }
}
