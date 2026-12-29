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
fn before_cursor_is_the_lines_text_up_to_the_cursor() {
    let before = |bytes: &[u8]| fed(30, 3, bytes).before_cursor();
    let prompt = before(b"Windows PowerShell\r\nPS C:\\x> ");
    assert_eq!(prompt.as_deref(), Some("PS C:\\x> "));
    // What `Start-Sleep` leaves: the cursor on the row under the command.
    let sleeping = before(b"PS C:\\x> Start-Sleep 30\r\n");
    assert_eq!(sleeping.as_deref(), Some(""));
    // A two-line prompt: its last row.
    let two_lines = before(b"me@host MINGW64 ~/x (main)\r\n$ ");
    assert_eq!(two_lines.as_deref(), Some("$ "));
    // Each wide character once, though it takes two cells.
    let wide = before("漢字@host:~$ ".as_bytes());
    assert_eq!(wide.as_deref(), Some("漢字@host:~$ "));
}

#[test]
fn a_prompt_that_colours_the_rest_of_its_line_is_read_and_text_there_is_not() {
    // `ESC[K` with a background set paints every cell after the cursor.
    let painted = fed(30, 2, b"\x1b[44mPS C:\\x> \x1b[K");
    assert_eq!(painted.before_cursor().as_deref(), Some("PS C:\\x> "));
    let typed = fed(30, 2, b"\x1b[44mPS C:\\x> dir\x1b[K\x1b[3D");
    assert_eq!(typed.before_cursor(), None);
}

#[test]
fn a_prompt_wrapped_by_a_narrow_terminal_is_read_whole() {
    let emulator = fed(10, 4, b"PS C:\\work\\papote> ");
    assert_eq!(emulator.screen().rows[..2], ["PS C:\\work", "\\papote>"]);
    assert_eq!(
        emulator.before_cursor().as_deref(),
        Some("PS C:\\work\\papote> ")
    );
    // A prompt that fills its row: the cursor waits on the last cell, which is before it.
    let full = fed(5, 2, b"C:\\x>");
    assert_eq!(full.screen().cursor_col, 4);
    assert_eq!(full.before_cursor().as_deref(), Some("C:\\x>"));
}

#[test]
fn before_cursor_is_none_when_something_is_drawn_after_it_or_on_the_alternate_screen() {
    assert_eq!(fed(30, 2, b"PS C:\\> abc\x1b[3D").before_cursor(), None);
    // The cursor moved back into a line that wraps on to the next row.
    assert_eq!(fed(5, 3, b"$ abcdefg\x1b[1;3H").before_cursor(), None);
    assert_eq!(fed(30, 2, b"\x1b[?1049h$ ").before_cursor(), None);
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
