//! What `ollama pull` prints while it downloads, read back from its run's log. It redraws a few
//! lines ten times a second with terminal escapes: a status (`pulling manifest`, `verifying sha256
//! digest`, `writing manifest`, `success`), and one bar per layer, `pulling 3e4cb1417446:  41%
//! ▕██      ▏ 1.0 GB/2.5 GB   38 MB/s   1m20s`. A failure ends with `Error: …`. The output is
//! untrusted text and its shape may change between Ollama's versions: what cannot be read is left
//! out, never guessed, and the size of a layer comes from the registry when it is known.

use crate::text::{clean, cut, strip_terminal};
use std::collections::BTreeMap;

/// The longest error kept, in characters.
const MAX_ERROR: usize = 300;
/// The most layers followed.
const MAX_BARS: usize = 64;

/// One layer's bar: how far, and its size as printed (`2.5 GB`), in bytes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Bar {
    pub percent: u8,
    pub size: Option<u64>,
}

/// What the output said so far: the bars by their 12 hex digits, the last status, and the error.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PullLog {
    pub bars: BTreeMap<String, Bar>,
    pub status: Option<String>,
    pub error: Option<String>,
}

impl PullLog {
    /// Reads more of the output; a line cut at a read's edge reads as little as it holds.
    pub fn feed(&mut self, text: &str) {
        for line in strip_terminal(text).lines() {
            self.line(&clean(line));
        }
    }

    fn line(&mut self, line: &str) {
        if let Some(rest) = line.strip_prefix("Error:") {
            let why = rest.trim();
            if !why.is_empty() {
                self.error = Some(cut(why, MAX_ERROR));
            }
            return;
        }
        if let Some(rest) = line.strip_prefix("pulling ") {
            let digest: String = rest.chars().take_while(char::is_ascii_hexdigit).collect();
            if digest.len() == 12 {
                if let Some(bar) = bar(&rest[12..])
                    && (self.bars.len() < MAX_BARS || self.bars.contains_key(&digest))
                {
                    self.bars.insert(digest, bar);
                }
                return;
            }
        }
        let status = line
            .trim_end_matches(|c: char| !c.is_ascii_alphanumeric())
            .trim();
        if [
            "pulling manifest",
            "verifying sha256 digest",
            "writing manifest",
            "success",
            "removing",
        ]
        .iter()
        .any(|s| status.starts_with(s))
        {
            self.status = Some(cut(status, 60));
        }
    }

    /// Whether Ollama said it is done.
    pub fn succeeded(&self) -> bool {
        self.status.as_deref() == Some("success")
    }
}

/// `:  41% ▕██ ▏ 1.0 GB/2.5 GB …` as a bar: the first `NN%`, and the size after the `/`.
fn bar(rest: &str) -> Option<Bar> {
    let words: Vec<&str> = rest.split_whitespace().collect();
    let percent = words
        .iter()
        .find_map(|w| w.strip_suffix('%')?.parse::<f64>().ok())?;
    if !(0.0..=100.0).contains(&percent) {
        return None;
    }
    // `1.0 GB/2.5 GB`: the size is the number after the slash and its unit; when done,
    // `2.5 GB` alone after the bar.
    let size = words.iter().enumerate().find_map(|(i, w)| {
        let (_, after) = w.split_once('/')?;
        human_bytes(after, words.get(i + 1).copied()?)
    });
    let size = size.or_else(|| {
        let end = words.iter().position(|w| w.ends_with('▏'))?;
        human_bytes(words.get(end + 1)?, words.get(end + 2)?)
    });
    Some(Bar {
        percent: percent.round() as u8,
        size,
    })
}

/// `2.5` `GB` as bytes, in Ollama's decimal units.
pub fn human_bytes(number: &str, unit: &str) -> Option<u64> {
    let n: f64 = number
        .parse()
        .ok()
        .filter(|n: &f64| n.is_finite() && *n >= 0.0)?;
    let scale = match unit {
        "B" => 1.0,
        "KB" => 1e3,
        "MB" => 1e6,
        "GB" => 1e9,
        "TB" => 1e12,
        _ => return None,
    };
    Some((n * scale).round() as u64)
}
