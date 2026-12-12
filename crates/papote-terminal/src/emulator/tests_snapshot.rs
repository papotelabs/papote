//! Snapshot round trips: a fresh emulator fed a snapshot holds what the original held, cell
//! for cell, history, cursor and modes included. xterm.js is checked against the same
//! snapshots outside the crate (wiki: Terminal plugin, the emulator's measurements).

use super::{Emulator, TermSize};
use alacritty_terminal::grid::Dimensions;
use alacritty_terminal::index::{Column, Line};
use alacritty_terminal::term::cell::Cell;

const HISTORY: usize = 50;

/// What a cell shows, with a tab (kept in the cell it started from) read as the space it drew.
fn cell_view(cell: &Cell) -> (char, String) {
    let c = if cell.c == '\t' { ' ' } else { cell.c };
    let link = cell.hyperlink().map(|l| format!("{}|{}", l.id(), l.uri()));
    let rest = format!(
        "{:?} {:?} {:?} {:?} {:?} {link:?}",
        cell.fg,
        cell.bg,
        cell.flags,
        cell.underline_color(),
        cell.zerowidth()
    );
    (c, rest)
}

/// Every row of the active screen, history first, as cell views.
fn grid_view(emulator: &Emulator) -> Vec<Vec<(char, String)>> {
    let grid = emulator.term.grid();
    let top = -(grid.history_size() as i32);
    (top..grid.screen_lines() as i32)
        .map(|line| {
            let row = &grid[Line(line)];
            (0..row.len()).map(|c| cell_view(&row[Column(c)])).collect()
        })
        .collect()
}

fn state_view(emulator: &Emulator) -> String {
    let grid = emulator.term.grid();
    let cursor = &grid.cursor;
    format!(
        "{:?} wrap={} pen={:?} saved={:?} mode={:?} style={:?}",
        cursor.point,
        cursor.input_needs_wrap,
        cell_view(&cursor.template),
        grid.saved_cursor.point,
        emulator.term.mode(),
        emulator.term.cursor_style()
    )
}

fn assert_same(original: &Emulator, copy: &Emulator) {
    assert_eq!(copy.size(), original.size());
    assert_eq!(copy.screen(), original.screen());
    assert_eq!(state_view(copy), state_view(original));
    assert_eq!(grid_view(copy), grid_view(original));
}

/// Feeds `input`, takes the snapshot, feeds it to a fresh emulator of the same size, and checks
/// both hold the same; then that both still agree once more output arrives (the snapshot left
/// the original as it was, and the copy continues as the original would).
fn round_trip(cols: u16, rows: u16, input: &[u8], after: &[u8]) -> Emulator {
    let size = TermSize::new(cols, rows);
    let mut original = Emulator::new(size, HISTORY);
    original.feed(input);
    let snapshot = original.snapshot();
    let mut copy = Emulator::new(size, HISTORY);
    copy.feed(&snapshot.bytes);
    assert_same(&original, &copy);
    // The copy's snapshot is the same bytes: nothing was lost on the way.
    assert_eq!(
        String::from_utf8_lossy(&copy.snapshot().bytes),
        String::from_utf8_lossy(&snapshot.bytes)
    );
    original.feed(after);
    copy.feed(after);
    assert_same(&original, &copy);
    copy
}

#[test]
fn plain_text_and_history_round_trip() {
    let mut input = String::new();
    for n in 0..80 {
        input.push_str(&format!("line {n}\r\n"));
    }
    input.push_str("$ ");
    round_trip(20, 5, input.as_bytes(), b"ls\r\n");
}

#[test]
fn colours_and_attributes_round_trip() {
    let input = "\x1b[1;31mbold red\x1b[0m \x1b[2;3;4mdim it ul\x1b[0m \x1b[7;9mrev strike\x1b[0m\r\n\
                 \x1b[38;5;123;48;5;45mindexed\x1b[0m \x1b[38;2;10;20;30;48;2;200;100;50mrgb\x1b[0m\r\n\
                 \x1b[4:3;58:2::255:0:0mcurly\x1b[0m \x1b[21mdouble\x1b[0m \x1b[8mhidden\x1b[0m\r\n\
                 \x1b[44m   blue spaces   \x1b[K\x1b[0m\r\n\
                 \x1b[95;102mbright\x1b[33m";
    round_trip(40, 8, input.as_bytes(), b" next");
}

#[test]
fn wide_and_combining_characters_round_trip() {
    // A wide character that does not fit at the end of a row wraps whole.
    let input = "漢字かな🦀 e\u{301} a\tb\r\n123456789漢x";
    round_trip(10, 4, input.as_bytes(), "字".as_bytes());
}

#[test]
fn soft_wraps_stay_soft_through_the_snapshot() {
    let copy = round_trip(8, 4, b"abcdefghijklmnopqrstuvwxyz\r\n$ ", b"");
    // Joined again when widened, which a hard break would prevent.
    let mut copy = copy;
    copy.resize(TermSize::new(30, 4));
    assert_eq!(copy.screen().rows[0], "abcdefghijklmnopqrstuvwxyz");
}

#[test]
fn a_wrapped_line_whose_last_row_is_blank_keeps_that_row() {
    // The space after `abcde` wraps onto a row of its own, which shows nothing.
    let copy = round_trip(5, 4, b"abcde \r\nx\r\n", b"y");
    assert_eq!(copy.screen().rows, ["abcde", "", "x", "y"]);
}

#[test]
fn a_cursor_waiting_to_wrap_round_trips() {
    // The row is full: the next character goes to the next row, not over the last cell.
    round_trip(5, 3, b"abcde", b"f");
    round_trip(6, 3, "abcd漢".as_bytes(), b"f");
}

#[test]
fn the_alternate_screen_round_trips_with_the_main_screen_under_it() {
    let mut input = Vec::new();
    for n in 0..30 {
        input.extend(format!("shell {n}\r\n").as_bytes());
    }
    input.extend(b"$ vim\x1b[?1049h\x1b[?1h\x1b=\x1b[?2004h\x1b[?1000h\x1b[?1006h\x1b[H\x1b[2J");
    input.extend(b"\x1b[1;1Hfirst\x1b[2;1H~\x1b[5;1H\x1b[7m status \x1b[0m\x1b[1;3H\x1b[6 q");
    let mut copy = round_trip(20, 5, &input, b"X");
    assert!(copy.alternate_screen());
    // Leaving vim shows the shell's screen and history, the cursor after the prompt.
    copy.feed(b"\x1b[?1049l");
    assert_eq!(copy.screen().rows[4], "$ vim");
    assert_eq!(copy.snapshot().history_lines, 26);
}

#[test]
fn leaving_the_alternate_screen_after_a_snapshot_matches_an_emulator_never_snapshotted() {
    let input: &[u8] = b"one\r\ntwo\r\n$ top\x1b[?1049h\x1b[Hframe\x1b[?25l";
    let mut snapshotted = Emulator::new(TermSize::new(15, 4), HISTORY);
    let mut untouched = Emulator::new(TermSize::new(15, 4), HISTORY);
    snapshotted.feed(input);
    untouched.feed(input);
    let _ = snapshotted.snapshot();
    let _ = snapshotted.snapshot();
    for emulator in [&mut snapshotted, &mut untouched] {
        emulator.feed(b"\x1b[2;1Hmore\x1b[?1049l\x1b[?25hback");
    }
    assert_same(&untouched, &snapshotted);
}

#[test]
fn modes_saved_cursor_and_pen_round_trip() {
    let input = b"\x1b[3;4H\x1b[32m\x1b7\x1b[1;1H\x1b[0mtext\x1b[?25l\x1b[4h\x1b[?7l\x1b[1;35;44m";
    round_trip(20, 5, input, b"\x1b8after");
}

#[test]
fn hyperlinks_round_trip() {
    let input = b"see \x1b]8;id=doc;https://example.com/a\x1b\\the docs\x1b]8;;\x1b\\ and \x1b]8;;https://b.example\x07b\x1b]8;;\x07.";
    round_trip(30, 3, input, b"");
}

#[test]
fn a_resized_terminal_round_trips_at_its_new_size() {
    let mut original = Emulator::new(TermSize::new(12, 4), HISTORY);
    original.feed(b"a long line that wraps twice\r\nshort\r\n$ ");
    original.resize(TermSize::new(7, 3));
    let snapshot = original.snapshot();
    assert_eq!(snapshot.size, TermSize::new(7, 3));
    let mut copy = Emulator::new(snapshot.size, HISTORY);
    copy.feed(&snapshot.bytes);
    assert_same(&original, &copy);
}
