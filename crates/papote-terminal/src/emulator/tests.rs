//! The emulator's state after feeding: text, colours, the alternate screen, resize, replies.

use super::{Emulator, TermSize};

fn emulator(cols: u16, rows: u16) -> Emulator {
    Emulator::new(TermSize::new(cols, rows), 100)
}

fn fed(cols: u16, rows: u16, bytes: &[u8]) -> Emulator {
    let mut emulator = emulator(cols, rows);
    emulator.feed(bytes);
    emulator
}

#[test]
fn plain_text_fills_rows_and_moves_the_cursor() {
    let screen = fed(20, 3, b"hello\r\nworld  ").screen();
    assert_eq!(screen.rows, ["hello", "world", ""]);
    assert_eq!((screen.cursor_row, screen.cursor_col), (1, 7));
    assert!(screen.cursor_visible);
    assert!(!screen.alternate_screen);
}

#[test]
fn bytes_cut_inside_a_sequence_or_a_character_are_joined() {
    let mut emulator = emulator(20, 2);
    let input = "a\x1b[31mé漢\x1b[0mz".as_bytes();
    for byte in input {
        emulator.feed(std::slice::from_ref(byte));
    }
    assert_eq!(emulator.screen().rows[0], "aé漢z");
    // The wide character takes two cells.
    assert_eq!(emulator.screen().cursor_col, 5);
}

#[test]
fn long_lines_wrap_and_old_rows_scroll_into_history() {
    let mut emulator = emulator(5, 2);
    emulator.feed(b"abcdefgh\r\n1\r\n2");
    assert_eq!(emulator.screen().rows, ["1", "2"]);
    let snapshot = emulator.snapshot();
    assert_eq!(snapshot.history_lines, 2);
    let text = String::from_utf8_lossy(&snapshot.bytes).into_owned();
    // The wrapped line is written whole, with no break where it wrapped.
    assert!(text.contains("abcdefgh\r\n1\r\n2"), "{text:?}");
}

#[test]
fn history_keeps_at_most_the_rows_asked() {
    let mut emulator = Emulator::new(TermSize::new(10, 2), 3);
    for n in 0..20 {
        emulator.feed(format!("{n}\r\n").as_bytes());
    }
    assert_eq!(emulator.snapshot().history_lines, 3);
}

#[test]
fn colours_are_kept_in_the_snapshot_not_in_the_text() {
    let mut emulator = fed(
        30,
        2,
        b"\x1b[1;31mred\x1b[0m \x1b[38;5;200mpink\x1b[48;2;1;2;3mrgb\x1b[0m",
    );
    assert_eq!(emulator.screen().rows[0], "red pinkrgb");
    let text = String::from_utf8(emulator.snapshot().bytes).unwrap_or_default();
    assert!(text.contains("\x1b[0;1;31mred"), "{text:?}");
    assert!(text.contains("\x1b[0;38;5;200mpink"), "{text:?}");
    assert!(text.contains("\x1b[0;38;5;200;48;2;1;2;3mrgb"), "{text:?}");
}

#[test]
fn a_vim_like_program_shows_the_alternate_screen_and_leaves_the_shell_behind() {
    let mut emulator = fed(20, 4, b"$ vim notes.txt\r\n");
    // What vim does: alternate screen, hidden cursor while drawing, a status line, the cursor.
    emulator.feed(b"\x1b[?1049h\x1b[?25l\x1b[H\x1b[2Jline one\r\n~\r\n~\x1b[4;1H\x1b[7m\"notes.txt\" 1L\x1b[0m\x1b[1;5H\x1b[?25h");
    let screen = emulator.screen();
    assert!(screen.alternate_screen);
    assert_eq!(screen.rows, ["line one", "~", "~", "\"notes.txt\" 1L"]);
    assert_eq!((screen.cursor_row, screen.cursor_col), (0, 4));

    // Quitting brings the shell's screen back, cursor where it was.
    emulator.feed(b"\x1b[?1049l");
    let screen = emulator.screen();
    assert!(!screen.alternate_screen);
    assert_eq!(screen.rows, ["$ vim notes.txt", "", "", ""]);
    assert_eq!((screen.cursor_row, screen.cursor_col), (1, 0));
}

#[test]
fn resize_rewraps_soft_wrapped_lines() {
    let mut emulator = fed(10, 3, b"0123456789abcde\r\n$ ");
    assert_eq!(emulator.screen().rows, ["0123456789", "abcde", "$"]);
    emulator.resize(TermSize::new(20, 3));
    assert_eq!(emulator.size(), TermSize::new(20, 3));
    assert_eq!(emulator.screen().rows, ["0123456789abcde", "$", ""]);
    emulator.resize(TermSize::new(5, 3));
    // Narrower: the line takes three rows; alacritty keeps the cursor on its row and pushes
    // the rows above it into the history.
    assert_eq!(emulator.screen().rows, ["abcde", "$", ""]);
    assert_eq!(emulator.snapshot().history_lines, 2);
}

#[test]
fn shrinking_then_growing_back_loses_no_text() {
    let mut emulator = fed(10, 3, b"0123456789abcde\r\n$ ");
    emulator.resize(TermSize::new(4, 3));
    emulator.resize(TermSize::new(10, 3));
    assert_eq!(emulator.screen().rows, ["0123456789", "abcde", "$"]);
}

#[test]
fn a_zero_size_is_raised_to_one_cell() {
    let emulator = Emulator::new(TermSize::new(0, 0), 10);
    assert_eq!(emulator.size(), TermSize::new(1, 1));
    assert_eq!(emulator.screen().rows, [""]);
}

#[test]
fn queries_are_answered_through_take_replies_only() {
    let mut emulator = fed(20, 5, b"ab\x1b[6n");
    assert_eq!(emulator.take_replies(), b"\x1b[1;3R");
    assert!(emulator.take_replies().is_empty());
}

#[test]
fn unanswered_replies_stop_growing_at_the_cap() {
    let mut emulator = emulator(20, 5);
    for _ in 0..20_000 {
        emulator.feed(b"\x1b[6n");
    }
    assert!(emulator.take_replies().len() <= super::MAX_PENDING_REPLIES);
}
