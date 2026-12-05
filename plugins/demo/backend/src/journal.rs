//! The rolls, kept in the plugin's data folder (`/data` in the component, `${data}` in the
//! manifest), one JSON line per roll. Memory is lost when the component is restarted after a
//! timeout or a trap, and when the plugin stops: the file is what lasts. Each open of it is a
//! file use the runner reports in the Activity pane.

use crate::dice::Roll;
use serde_json::Value;
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};

/// How many recent rolls the tab shows.
pub const RECENT: usize = 5;

/// The file's name in the data folder.
pub const FILE: &str = "rolls.jsonl";

/// The rolls so far: how many, and the last ones, newest first.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Journal {
    pub count: u64,
    pub recent: Vec<Roll>,
}

impl Journal {
    /// Reads the journal from its text: lines that are not a roll are skipped.
    pub fn parse(text: &str) -> Journal {
        let mut journal = Journal::default();
        for roll in text
            .lines()
            .filter_map(|l| serde_json::from_str::<Value>(l).ok())
            .filter_map(|v| Roll::from_json(&v))
        {
            journal.push(roll);
        }
        journal
    }

    /// Counts a roll and keeps it among the recent ones.
    pub fn push(&mut self, roll: Roll) {
        self.count += 1;
        self.recent.insert(0, roll);
        self.recent.truncate(RECENT);
    }

    /// `history`'s answer and the `rolled` event's data (`History` in shared/types.ts).
    pub fn to_json(&self) -> Value {
        serde_json::json!({
            "count": self.count,
            "recent": self.recent.iter().map(Roll::to_json).collect::<Vec<_>>(),
        })
    }
}

/// The journal's path in `data`.
pub fn path(data: &Path) -> PathBuf {
    data.join(FILE)
}

/// The most of the journal's end that [`load`] reads. A longer journal counts only the rolls in
/// that tail: the file grows without bound, the memory used to read it must not.
pub const MAX_TAIL: u64 = 256 * 1024;

/// Reads the journal from `data`, its last [`MAX_TAIL`] bytes at most; a missing file is an
/// empty journal.
pub fn load(data: &Path) -> std::io::Result<Journal> {
    let mut file = match std::fs::File::open(path(data)) {
        Ok(f) => f,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Journal::default()),
        Err(e) => return Err(e),
    };
    let len = file.metadata()?.len();
    let cut = len > MAX_TAIL;
    if cut {
        file.seek(SeekFrom::Start(len - MAX_TAIL))?;
    }
    let mut bytes = Vec::new();
    file.take(MAX_TAIL).read_to_end(&mut bytes)?;
    let text = String::from_utf8_lossy(&bytes);
    // The cut falls inside a line: drop its end.
    let text = if cut { text.split_once('\n').map_or("", |(_, rest)| rest) } else { &text };
    Ok(Journal::parse(text))
}

/// Appends one roll to the journal in `data`, creating it.
pub fn append(data: &Path, roll: &Roll) -> std::io::Result<()> {
    let mut file = std::fs::OpenOptions::new().create(true).append(true).open(path(data))?;
    writeln!(file, "{}", roll.to_json())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dice::roll;
    use crate::testing::temp_dir;

    #[test]
    fn keeps_the_count_and_the_last_five() {
        let mut j = Journal::default();
        for i in 1..=7u64 {
            j.push(roll(1, 6, move || i));
        }
        assert_eq!(j.count, 7);
        assert_eq!(j.recent.len(), RECENT);
        assert_eq!(j.recent[0].rolls, [2]); // 7 % 6 + 1: the newest first
        assert_eq!(j.to_json()["recent"].as_array().map(Vec::len), Some(RECENT));
    }

    #[test]
    fn parsing_skips_lines_that_are_not_rolls() {
        let text = "{\"count\":1,\"sides\":6,\"rolls\":[4],\"total\":4}\nnot json\n{\"count\":1}\n\n";
        let j = Journal::parse(text);
        assert_eq!(j.count, 1);
        assert_eq!(j.recent[0].total, 4);
    }

    #[test]
    fn reads_only_the_tail_of_a_long_journal() {
        let data = temp_dir("journal-tail");
        let line = "{\"count\":1,\"sides\":6,\"rolls\":[4],\"total\":4}\n";
        let lines = MAX_TAIL as usize / line.len() * 3;
        std::fs::write(path(&data), line.repeat(lines)).unwrap();
        let j = load(&data).unwrap();
        assert!(j.count > 0 && (j.count as usize) < lines, "{}", j.count);
        assert_eq!(j.recent.len(), RECENT);
        std::fs::remove_dir_all(&data).unwrap();
    }

    #[test]
    fn appends_and_loads_back() {
        let data = temp_dir("journal");
        assert_eq!(load(&data).unwrap(), Journal::default(), "no file yet");
        let a = roll(2, 6, || 1);
        let b = roll(1, 20, || 9);
        append(&data, &a).unwrap();
        append(&data, &b).unwrap();
        let j = load(&data).unwrap();
        assert_eq!(j.count, 2);
        assert_eq!(j.recent, [b, a]);
        std::fs::remove_dir_all(&data).unwrap();
    }
}
