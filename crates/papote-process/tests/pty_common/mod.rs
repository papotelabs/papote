//! What the terminal tests of both platforms share: following a terminal's output as text,
//! and typing into it.

#![allow(
    dead_code,
    reason = "each test binary uses a part of the shared helpers"
)]

use papote_process::Spec;
use papote_process::pty::{Pty, PtyReader, PtySize, PtyWriter, spawn};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::io::{AsyncReadExt, AsyncWriteExt};

/// How long a test waits for anything the terminal is to show or do.
pub const LIMIT: Duration = Duration::from_secs(20);

/// What the terminal has written so far, read by a task of its own, escape sequences removed.
#[derive(Clone, Default)]
pub struct Screen(Arc<Mutex<Vec<u8>>>);

impl Screen {
    pub fn follow(mut reader: PtyReader) -> (Self, tokio::task::JoinHandle<()>) {
        let screen = Self::default();
        let bytes = Arc::clone(&screen.0);
        let task = tokio::spawn(async move {
            let mut buf = [0u8; 4096];
            while let Ok(n @ 1..) = reader.read(&mut buf).await {
                bytes.lock().unwrap().extend_from_slice(&buf[..n]);
            }
        });
        (screen, task)
    }

    pub fn text(&self) -> String {
        strip(&String::from_utf8_lossy(&self.0.lock().unwrap()))
    }

    /// Waits until the text, from byte `from` on, holds `needle`; returns where it ends.
    pub async fn wait_for(&self, from: usize, needle: &str) -> usize {
        let found = tokio::time::timeout(LIMIT, async {
            loop {
                let text = self.text();
                if let Some(at) = text.get(from..).and_then(|t| t.find(needle)) {
                    return from + at + needle.len();
                }
                tokio::time::sleep(Duration::from_millis(50)).await;
            }
        })
        .await;
        found.unwrap_or_else(|_| panic!("no {needle:?} in {:?}", self.text()))
    }
}

/// The text without CSI (`ESC [ … letter`) and OSC (`ESC ] … BEL`) sequences, and with a
/// cursor-forward (`ESC [ n C`), which the Windows console writes for a run of spaces, as one
/// space.
pub fn strip(raw: &str) -> String {
    let mut out = String::new();
    let mut chars = raw.chars();
    while let Some(c) = chars.next() {
        if c != '\x1b' {
            out.push(c);
            continue;
        }
        match chars.next() {
            Some('[') => skip_csi(&mut chars, &mut out),
            Some(']') => skip_osc(&mut chars),
            _ => {}
        }
    }
    out
}

/// Consumes a CSI sequence up to its final letter, leaving a space for a cursor-forward.
fn skip_csi(chars: &mut impl Iterator<Item = char>, out: &mut String) {
    if let Some(last) = chars.find(char::is_ascii_alphabetic)
        && last == 'C'
    {
        out.push(' ');
    }
}

/// Consumes an OSC sequence up to its BEL.
fn skip_osc(chars: &mut impl Iterator<Item = char>) {
    chars.any(|c| c == '');
}

/// Types `line` and Enter (`\r`, as a terminal sends it).
pub async fn type_line(input: &mut PtyWriter, line: &str) {
    input.write_all(line.as_bytes()).await.unwrap();
    input.write_all(b"\r").await.unwrap();
    input.flush().await.unwrap();
}

/// Starts `spec` on a terminal of `size`, with its output followed.
pub fn start(spec: &Spec, size: PtySize) -> (Pty, Screen, PtyWriter, tokio::task::JoinHandle<()>) {
    let mut pty = spawn(spec, size).unwrap();
    let (screen, reading) = Screen::follow(pty.take_reader().unwrap());
    let input = pty.take_writer().unwrap();
    assert!(pty.take_reader().is_none(), "taken once");
    (pty, screen, input, reading)
}
