use super::*;

/// A read of `finished` lines (each ending with `\n`) starting at `from`, then `writing`.
fn read(from: u64, finished: &str, writing: &str) -> LogRead {
    LogRead {
        text: format!("{finished}{writing}"),
        from,
        cursor: from + finished.chars().count() as u64,
        dropped_chars: 0,
    }
}

fn caps(chars: usize, lines: usize) -> Caps {
    Caps { chars, lines }
}

#[test]
fn a_read_under_the_caps_is_whole_and_continues_at_the_end() {
    let shaped = shape(read(10, "a\nb\n", "$ "), Keep::Head, caps(100, 100));
    assert_eq!(shaped.text, "a\nb\n$ ");
    assert_eq!((shaped.from, shaped.cursor), (10, 14));
    assert!(!shaped.more);
    assert_eq!(shaped.omitted, 0);
}

#[test]
fn a_head_read_keeps_the_first_lines_and_continues_after_them() {
    let shaped = shape(read(0, "one\ntwo\nthree\n", "$ "), Keep::Head, caps(100, 2));
    assert_eq!(shaped.text, "one\ntwo\n");
    assert_eq!(shaped.cursor, 8);
    assert!(shaped.more);
    assert_eq!(shaped.omitted, 2, "three and the prompt");

    let by_chars = shape(read(0, "one\ntwo\nthree\n", ""), Keep::Head, caps(9, 100));
    assert_eq!((by_chars.text.as_str(), by_chars.cursor), ("one\ntwo\n", 8));
}

#[test]
fn a_tail_read_keeps_the_last_lines_and_says_where_they_start() {
    let shaped = shape(read(0, "one\ntwo\nthree\n", "$ "), Keep::Tail, caps(100, 2));
    assert_eq!(shaped.text, "three\n$ ");
    assert_eq!((shaped.from, shaped.cursor), (8, 14));
    assert!(!shaped.more);
    assert_eq!(shaped.omitted, 2);
}

#[test]
fn a_line_longer_than_the_cap_is_cut() {
    let long = format!("{}\n", "x".repeat(50));
    let head = shape(read(0, &long, ""), Keep::Head, caps(20, 10));
    assert_eq!((head.text.len(), head.cursor, head.more), (20, 20, true));
    let tail = shape(read(0, &format!("a\n{long}"), ""), Keep::Tail, caps(20, 10));
    assert_eq!(tail.text, format!("{}\n", "x".repeat(19)));
    assert_eq!((tail.from, tail.cursor, tail.omitted), (33, 53, 1));
}

#[test]
fn blank_runs_and_repeats_are_compacted_and_positions_kept() {
    let shaped = shape(
        read(0, "a\n\n\n\nok\nok\nok\nb\n", "b"),
        Keep::Head,
        caps(1000, 1000),
    );
    assert_eq!(
        shaped.text, "a\n\nok\n… repeated 3 times\nb\nb",
        "b is being written"
    );
    assert_eq!(shaped.cursor, 16, "counted before compaction");
}

#[test]
fn what_the_log_lost_is_said() {
    let mut lost = read(40, "a\n", "");
    lost.dropped_chars = 30;
    assert_eq!(shape(lost, Keep::Head, caps(100, 100)).dropped, 30);
}
