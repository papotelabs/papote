//! The snapshot: the bytes that make a freshly reset terminal show what the emulator holds
//! (wiki: Terminal widget, Attaching).
//!
//! Rows are written as text, history first, and the history scrolls off the top as a terminal
//! receiving the output would have scrolled it. A soft-wrapped row is written to its last
//! column with no line break, so the receiving terminal wraps it itself and still knows the two
//! rows are one line: xterm.js then reflows them on a resize as if it had seen the original
//! output. The alternate screen, when on, is entered after the main one is written, so a
//! program leaving it (`ESC [?1049l`) finds the main screen and its cursor underneath.
//!
//! Not reproduced (none of it is held where alacritty lets it be read): the scrolling region,
//! custom tab stops, the active character set and the window title. A full-screen program
//! sets the first three again on its next redraw; the title is the plugin's tab name anyway.

use super::style::{Pen, is_blank, write_cell_text};
use alacritty_terminal::event::EventListener;
use alacritty_terminal::grid::{Dimensions, Grid, Row};
use alacritty_terminal::index::{Column, Line, Point};
use alacritty_terminal::term::cell::{Cell, Flags};
use alacritty_terminal::term::{Term, TermMode};
use alacritty_terminal::vte::ansi::CursorShape;
use std::fmt::Write as _;

/// Cells that hold no character of their own: the right half of a wide character, and the
/// blank left at the end of a row when a wide character did not fit and wrapped.
const SPACERS: Flags = Flags::WIDE_CHAR_SPACER.union(Flags::LEADING_WIDE_CHAR_SPACER);

/// Writes the snapshot of `term`, and says how many rows of history it holds. It needs `&mut`
/// only to read the main screen while the alternate one is shown: alacritty keeps the hidden
/// screen private, so the two are swapped for the read and swapped back, and the alternate
/// screen, which swapping in clears, is restored from a copy (rows × columns cells; it has no
/// history).
pub(super) fn write_snapshot<T: EventListener>(term: &mut Term<T>) -> (String, usize) {
    // Reset first: the snapshot is complete on its own, whatever the receiver held.
    let mut out = String::from("\x1bc");
    let mut history = term.grid().history_size();
    if term.mode().contains(TermMode::ALT_SCREEN) {
        let alternate = term.grid().clone();
        term.swap_alt();
        history = term.grid().history_size();
        write_rows(term.grid(), &mut out);
        write_position(term.grid().cursor.point, &mut out);
        term.swap_alt();
        *term.grid_mut() = alternate;
        out.push_str("\x1b[?1049h\x1b[H");
        write_rows(term.grid(), &mut out);
    } else {
        write_rows(term.grid(), &mut out);
    }
    write_modes(term, &mut out);
    write_cursor(term.grid(), &mut out);
    (out, history)
}

/// Writes every row of `grid`, its history first, with `\r\n` between lines and nothing
fn write_rows(grid: &Grid<Cell>, out: &mut String) {
    let columns = grid.columns();
    let top = -i32::try_from(grid.history_size()).unwrap_or(i32::MAX);
    let bottom = i32::try_from(grid.screen_lines()).unwrap_or(i32::MAX);
    let mut pen = Pen::default();
    let mut continues = false;
    for line in top..bottom {
        let row = &grid[Line(line)];
        let (end, wrapped) = row_extent(row, columns, continues);
        continues = wrapped;
        pen = write_row_cells(row, end, pen, out);
        if line + 1 < bottom && !wrapped {
            // A line feed that scrolls fills the new row with the pen's background.
            pen = switch_pen(pen, Pen::default(), out);
            out.push_str("\r\n");
        }
    }
    switch_pen(pen, Pen::default(), out);
}

/// How far to write `row` and whether it wraps into the next one. `after_wrapped` is whether
/// the row before wrapped into this one.
fn row_extent(row: &Row<Cell>, columns: usize, after_wrapped: bool) -> (usize, bool) {
    let len = row.len().min(columns);
    let wrapped = len == columns && len > 0 && row[Column(len - 1)].flags.contains(Flags::WRAPLINE);
    let end = if wrapped { len } else { content_end(row, len) };
    // The row after a wrapped one needs a character, even blank: the line break written
    // after it would otherwise cancel the pending wrap, and the row would not exist.
    let end = if after_wrapped {
        end.max(len.min(1))
    } else {
        end
    };
    (end, wrapped)
}

/// Writes the first `end` cells of `row` that are not spacers, switching the pen as they ask;
/// the pen now in force.
fn write_row_cells(row: &Row<Cell>, end: usize, mut pen: Pen, out: &mut String) -> Pen {
    for column in 0..end {
        let cell = &row[Column(column)];
        if cell.flags.intersects(SPACERS) {
            continue;
        }
        pen = switch_pen(pen, Pen::of(cell), out);
        write_cell_text(cell, out);
    }
    pen
}

/// The column after the last non-blank cell among the first `len` of `row`; 0 for a blank row.
fn content_end(row: &Row<Cell>, len: usize) -> usize {
    (0..len)
        .rev()
        .find(|&c| !is_blank(&row[Column(c)]))
        .map_or(0, |c| c + 1)
}

/// Writes the switch from `from` to `to` and returns the pen now in force.
fn switch_pen(from: Pen, to: Pen, out: &mut String) -> Pen {
    from.switch_to(&to, out);
    to
}

/// Writes the active screen's cursor: the saved one (`ESC 7`), then the position, the pending
/// wrap (the cursor sat past the last column, so the next character starts a new row) and the
/// pen the next character gets.
fn write_cursor(grid: &Grid<Cell>, out: &mut String) {
    let saved = &grid.saved_cursor;
    write_position(saved.point, out);
    let saved_pen = switch_pen(Pen::default(), Pen::of(&saved.template), out);
    out.push_str("\x1b7");

    let cursor = &grid.cursor;
    let mut pen = saved_pen;
    if cursor.input_needs_wrap {
        // Writing the last cell again leaves the receiver's cursor waiting to wrap, as ours is.
        let row = &grid[cursor.point.line];
        let mut column = cursor.point.column.0.min(row.len().saturating_sub(1));
        if column > 0 && row[Column(column)].flags.contains(Flags::WIDE_CHAR_SPACER) {
            column -= 1;
        }
        let cell = &row[Column(column)];
        write_position(Point::new(cursor.point.line, Column(column)), out);
        pen = switch_pen(pen, Pen::of(cell), out);
        write_cell_text(cell, out);
    } else {
        write_position(cursor.point, out);
    }
    switch_pen(pen, Pen::of(&cursor.template), out);
}

/// Writes a CUP to `point` (a screen line, from 0).
fn write_position(point: Point, out: &mut String) {
    let _ = write!(out, "\x1b[{};{}H", point.line.0 + 1, point.column.0 + 1);
}

/// Writes the modes that differ from a reset terminal's, and the cursor's shape.
fn write_modes<T: EventListener>(term: &Term<T>, out: &mut String) {
    let mode = *term.mode();
    for (flag, on) in [
        (TermMode::APP_CURSOR, "\x1b[?1h"),
        (TermMode::APP_KEYPAD, "\x1b="),
        (TermMode::BRACKETED_PASTE, "\x1b[?2004h"),
        (TermMode::MOUSE_REPORT_CLICK, "\x1b[?1000h"),
        (TermMode::MOUSE_DRAG, "\x1b[?1002h"),
        (TermMode::MOUSE_MOTION, "\x1b[?1003h"),
        (TermMode::UTF8_MOUSE, "\x1b[?1005h"),
        (TermMode::SGR_MOUSE, "\x1b[?1006h"),
        (TermMode::FOCUS_IN_OUT, "\x1b[?1004h"),
        (TermMode::INSERT, "\x1b[4h"),
        (TermMode::LINE_FEED_NEW_LINE, "\x1b[20h"),
        // Origin mode homes the cursor; the cursor is written after it.
        (TermMode::ORIGIN, "\x1b[?6h"),
    ] {
        if mode.contains(flag) {
            out.push_str(on);
        }
    }
    for (flag, off) in [
        (TermMode::SHOW_CURSOR, "\x1b[?25l"),
        (TermMode::LINE_WRAP, "\x1b[?7l"),
        (TermMode::ALTERNATE_SCROLL, "\x1b[?1007l"),
    ] {
        if !mode.contains(flag) {
            out.push_str(off);
        }
    }
    let style = term.cursor_style();
    let code = match style.shape {
        CursorShape::Block | CursorShape::HollowBlock => 2,
        CursorShape::Underline => 4,
        CursorShape::Beam => 6,
        CursorShape::Hidden => return,
    } - u8::from(style.blinking);
    if code != 2 {
        let _ = write!(out, "\x1b[{code} q");
    }
}
