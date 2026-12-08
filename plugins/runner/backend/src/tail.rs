//! The last error lines of a run that failed, for the Run tab's failure banner (the mockup's
//! `failed` page): read from the end of the run's stored log ([`last_chunks`]), the lines whose
//! start or words say error, as the log widget's `detectLevel` reads a leading `ERROR` or
//! `error:`, plus the usual compilers' and runtimes' (`file(3,23): error TS2307`, `TypeError:
//! …`, `npm ERR!`); with none, the last lines the program wrote to stderr. The text is plain: no
//! ANSI escape, what follows the last carriage return, at most [`LINE_CHARS`] characters. It is
//! the program's text, untrusted: the view shows it as text.

use crate::logtext::{as_last_written, plain};
use serde_json::{Value, json};

/// The bytes read from the end of the log.
pub const TAIL_BYTES: u64 = 16 * 1024;
/// The lines given at most.
pub const MAX_LINES: usize = 3;
/// A line's characters at most.
const LINE_CHARS: usize = 300;

/// The output of the stored `records` (oldest first) within their last [`TAIL_BYTES`] of text, as
/// `[{ stream, text }]` oldest first, and whether it starts inside the log (`more`: the records
/// do not start at its beginning). A record that would pass the budget gives its end, cut on a
/// character boundary: the pump joins what came within 100 ms into one record of up to 48 KiB,
/// so a compiler's errors printed in one burst are one record larger than the budget.
pub fn last_chunks(records: &[Value], more: bool) -> (Vec<Value>, bool) {
    let mut chunks: Vec<Value> = Vec::new();
    let mut size = 0;
    let mut cut = more;
    for r in records.iter().rev().filter(|r| r["text"].is_string()) {
        let text = r["text"].as_str().unwrap_or_default();
        let left = (TAIL_BYTES - size) as usize;
        if text.len() > left {
            let mut from = text.len() - left;
            while !text.is_char_boundary(from) {
                from += 1;
            }
            if from < text.len() {
                chunks.push(json!({ "stream": r["stream"], "text": &text[from..] }));
            }
            cut = true;
            break;
        }
        size += text.len() as u64;
        chunks.push(json!({ "stream": r["stream"], "text": text }));
    }
    chunks.reverse();
    (chunks, cut)
}

/// The line as shown: after its last carriage return, plain, trimmed, cut.
fn shown(line: &str) -> String {
    let text = plain(as_last_written(line));
    let text = text.trim();
    match text.char_indices().nth(LINE_CHARS) {
        Some((at, _)) => format!("{}…", &text[..at]),
        None => text.to_owned(),
    }
}

/// Whether a plain line reads as an error.
pub fn is_error(line: &str) -> bool {
    let first = line.split(|c: char| !c.is_ascii_alphanumeric()).next().unwrap_or("");
    if matches!(first, "ERROR" | "ERR" | "FATAL" | "PANIC") {
        return true;
    }
    let lower = line.to_ascii_lowercase();
    lower.starts_with("error:")
        || lower.starts_with("error[")
        || lower.contains(": error")
        || lower.contains(" err!")
        || line.contains("Error:")
        || line.starts_with("thread '") && line.contains("panicked")
}

/// The complete lines of `chunks` (`[{ stream, text }]` in the order read), each stream's lines
/// joined across chunks, in the order they were completed; an unfinished line ends the list.
/// The first line is dropped when `cut` (the read started inside the log, maybe mid-line).
/// Not [`crate::logtext::lines_of`], which reads one text: here each stream's lines stay apart,
/// so an error line is given with the stream it came on.
pub fn lines(chunks: &[Value], cut: bool) -> Vec<(String, String)> {
    let mut open: Vec<(String, String)> = Vec::new();
    let mut done = Vec::new();
    for chunk in chunks {
        let stream = chunk["stream"].as_str().unwrap_or("stdout").to_owned();
        let text = chunk["text"].as_str().unwrap_or_default();
        let at = match open.iter().position(|(s, _)| *s == stream) {
            Some(at) => at,
            None => {
                open.push((stream.clone(), String::new()));
                open.len() - 1
            }
        };
        let mut parts = text.split('\n').peekable();
        while let Some(part) = parts.next() {
            open[at].1.push_str(part);
            if parts.peek().is_some() {
                done.push((stream.clone(), std::mem::take(&mut open[at].1)));
            }
        }
    }
    done.extend(open.into_iter().filter(|(_, text)| !text.is_empty()));
    if cut && !done.is_empty() {
        done.remove(0);
    }
    done
}

/// The last error lines of `chunks`, or with none the last stderr lines: `[{ text, stream }]`,
/// oldest first, never a `system` line, never an empty one.
pub fn error_lines(chunks: &[Value], cut: bool) -> Vec<Value> {
    let all: Vec<(String, String)> = lines(chunks, cut)
        .into_iter()
        .filter(|(stream, _)| stream != "system")
        .map(|(stream, text)| (stream, shown(&text)))
        .filter(|(_, text)| !text.is_empty())
        .collect();
    let errors: Vec<&(String, String)> = all.iter().filter(|(_, text)| is_error(text)).collect();
    let picked = if errors.is_empty() { all.iter().filter(|(s, _)| s == "stderr").collect() } else { errors };
    let from = picked.len().saturating_sub(MAX_LINES);
    picked[from..].iter().map(|(stream, text)| json!({ "text": text, "stream": stream })).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn chunk(stream: &str, text: &str) -> Value {
        json!({ "stream": stream, "ts": 1, "text": text })
    }

    #[test]
    fn lines_join_a_stream_across_chunks_and_keep_the_streams_apart() {
        let got = lines(&[chunk("stdout", "a"), chunk("stderr", "x\n"), chunk("stdout", "b\nc")], false);
        let got: Vec<(&str, &str)> = got.iter().map(|(s, t)| (s.as_str(), t.as_str())).collect();
        assert_eq!(got, [("stderr", "x"), ("stdout", "ab"), ("stdout", "c")]);
    }

    #[test]
    fn a_read_from_inside_the_log_drops_its_first_line() {
        let got = lines(&[chunk("stdout", "tail of a line\nwhole\n")], true);
        assert_eq!(got, [("stdout".to_owned(), "whole".to_owned())]);
    }

    #[test]
    fn error_lines_are_the_last_three_that_say_error() {
        let chunks = [
            chunk("system", "pnpm build  (in C:\\w)\n"),
            chunk("stdout", "> tsc -b\n"),
            chunk("stdout", "src/a.ts(3,23): error TS2307: Cannot find module './ui/Toast'.\n"),
            chunk("stdout", "\u{1b}[31merror\u{1b}[0m: could not compile\n"),
            chunk("stderr", "TypeError: x is undefined\n"),
            chunk("stdout", "ERROR  something broke\n"),
            chunk("stdout", "Found 2 errors.\n"),
            chunk("system", "failed: exit code 2\n"),
        ];
        let texts: Vec<String> = error_lines(&chunks, false).iter().map(|l| l["text"].as_str().unwrap().to_owned()).collect();
        assert_eq!(texts, ["error: could not compile", "TypeError: x is undefined", "ERROR  something broke"]);
    }

    #[test]
    fn with_no_error_word_the_last_stderr_lines_are_given() {
        let chunks = [chunk("stdout", "working\n"), chunk("stderr", "boom\n"), chunk("system", "failed: exit code 2\n")];
        assert_eq!(error_lines(&chunks, false), [json!({ "text": "boom", "stream": "stderr" })]);
    }

    #[test]
    fn a_line_is_shown_after_its_last_carriage_return_and_cut() {
        assert_eq!(shown("10%\r50%\rERROR done\r"), "ERROR done");
        assert_eq!(shown(&"x".repeat(400)).chars().count(), LINE_CHARS + 1);
        assert_eq!(plain("\u{1b}]8;;https://a\u{7}link\u{1b}]8;;\u{1b}\\ ok"), "link ok");
    }

    #[test]
    fn a_record_past_the_budget_gives_its_end_on_a_character_boundary() {
        // 'é' is two bytes: the cut falls inside one and moves past it.
        let big = format!("x{}", "é".repeat(TAIL_BYTES as usize));
        let records = [json!({ "c": 1, "stream": "stdout", "ts": 1, "text": big }), json!({ "c": 2, "stream": "system", "ts": 2, "text": "end\n" })];
        let (chunks, cut) = last_chunks(&records, false);
        assert!(cut);
        assert_eq!(chunks.len(), 2);
        let kept = chunks[0]["text"].as_str().unwrap();
        assert!(kept.len() as u64 <= TAIL_BYTES - 4 && kept.chars().all(|c| c == 'é'), "{}", kept.len());
        assert_eq!(chunks[1]["text"], "end\n");
        // Records within the budget are given whole, and `more` says the log starts before them.
        let small = [json!({ "c": 1, "stream": "stderr", "ts": 1, "text": "boom\n" })];
        assert_eq!(last_chunks(&small, true), (vec![json!({ "stream": "stderr", "text": "boom\n" })], true));
    }

    #[test]
    fn plain_words_are_not_errors() {
        assert!(!is_error("Found 2 errors."));
        assert!(!is_error("no errors here"));
        assert!(is_error("npm ERR! code ELIFECYCLE"));
        assert!(is_error("thread 'main' panicked at src/main.rs:2:5:"));
    }
}
