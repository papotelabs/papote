//! The VT emulator a session's output is parsed in (wiki: Terminal plugin, Decisions 4).
//!
//! It holds the exact screen, the alternate-screen flag and the history of one session, so the
//! core can give a widget that attaches a [`Snapshot`] instead of replaying old bytes, and an
//! agent's `read { screen: true }` the visible rows of a full-screen program as text
//! ([`Emulator::screen`]). It is pure: bytes in, state out, no PTY and no IO.
//!
//! The parser is `alacritty_terminal`'s, chosen over `vt100` (measured 2026-12-04, release
//! build, 120 × 40, 10,000 rows of history): 50 MB of plain lines in 0.45 s against 1.2 s, of
//! mixed colours and full-screen frames in 0.35 s against 0.72 s; about 30 MiB against 20 to
//! 26 MiB once the history is full. It also keeps what a faithful snapshot needs and `vt100`
//! does not: soft wraps that reflow on a resize (as xterm.js does), the pending wrap,
//! underline styles, strikeout and hyperlinks.
//!
//! Widths: alacritty measures characters with Unicode 11 tables or later. xterm.js's default
//! (Unicode 6) makes most emoji one cell, so the widget must load its Unicode 11 add-on, or the
//! two disagree on where rows wrap.

mod snapshot;
mod style;

#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_snapshot;

use alacritty_terminal::event::{Event, EventListener};
use alacritty_terminal::grid::{Dimensions, Row};
use alacritty_terminal::index::{Column, Line};
use alacritty_terminal::term::cell::{Cell, Flags};
use alacritty_terminal::term::{Config, Term, TermMode};
use alacritty_terminal::vte::ansi::Processor;
use std::sync::{Arc, Mutex};

/// The most reply bytes kept between two [`Emulator::take_replies`]: a program that floods
/// queries while nobody takes the answers cannot grow memory.
const MAX_PENDING_REPLIES: usize = 64 * 1024;

/// A terminal's size in character cells. Both sides are at least 1: a terminal of no cell
/// has no screen to keep (the widget never sends less than 20 × 5).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TermSize {
    cols: u16,
    rows: u16,
}

impl TermSize {
    /// A size of `cols` × `rows`, each raised to 1 when 0.
    pub fn new(cols: u16, rows: u16) -> Self {
        Self {
            cols: cols.max(1),
            rows: rows.max(1),
        }
    }

    /// Columns, at least 1.
    pub fn cols(self) -> u16 {
        self.cols
    }

    /// Rows, at least 1.
    pub fn rows(self) -> u16 {
        self.rows
    }
}

impl Dimensions for TermSize {
    fn total_lines(&self) -> usize {
        usize::from(self.rows)
    }

    fn screen_lines(&self) -> usize {
        usize::from(self.rows)
    }

    fn columns(&self) -> usize {
        usize::from(self.cols)
    }
}

/// What a widget is sent when it attaches, before the live output: the bytes that repaint the
/// screen, its history and its modes on a terminal of the same size. They begin with a reset
/// (`ESC c`), so they are complete whatever the receiving terminal showed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Snapshot {
    /// UTF-8 escape sequences and text, to be written to the terminal as they are.
    pub bytes: Vec<u8>,
    /// The size the bytes were laid out for: the receiver must have it before writing them,
    /// or wrapped rows break at other columns.
    pub size: TermSize,
    /// Whether a full-screen program had the alternate screen on.
    pub alternate_screen: bool,
    /// How many rows of history the bytes hold, above the screen.
    pub history_lines: usize,
}

/// The visible screen as text, for an agent (`terminal.read { screen: true }`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScreenText {
    /// One string per row, top to bottom, every row of the screen; trailing spaces removed.
    pub rows: Vec<String>,
    /// The cursor's row, from 0 at the top of the screen.
    pub cursor_row: u16,
    /// The cursor's column, from 0, counted in cells (a wide character is two).
    pub cursor_col: u16,
    /// Whether the program shows the cursor.
    pub cursor_visible: bool,
    /// Whether the alternate screen is on (a full-screen program runs).
    pub alternate_screen: bool,
}

/// Collects the answers the terminal owes the program (to `ESC [c`, `ESC [6n` and the like).
#[derive(Clone, Default)]
struct Replies(Arc<Mutex<Vec<u8>>>);

impl EventListener for Replies {
    fn send_event(&self, event: Event) {
        if let Event::PtyWrite(text) = event
            && let Ok(mut pending) = self.0.lock()
            && pending.len() + text.len() <= MAX_PENDING_REPLIES
        {
            pending.extend_from_slice(text.as_bytes());
        }
    }
}

/// One session's terminal state. Feed it every byte the PTY gives, in order.
pub struct Emulator {
    term: Term<Replies>,
    parser: Processor,
    replies: Replies,
}

impl Emulator {
    /// An empty terminal of `size` that keeps up to `history` rows above the screen (the
    /// session's `scrollbackLines`).
    pub fn new(size: TermSize, history: usize) -> Self {
        let replies = Replies::default();
        let config = Config {
            scrolling_history: history,
            ..Config::default()
        };
        Self {
            term: Term::new(config, &size, replies.clone()),
            parser: Processor::new(),
            replies,
        }
    }

    /// Parses output. Bytes may be cut anywhere, even inside a sequence or a UTF-8 character:
    /// the parser keeps the partial state until the next call.
    pub fn feed(&mut self, bytes: &[u8]) {
        self.parser.advance(&mut self.term, bytes);
    }

    /// Changes the size, as the PTY's is changed. Lines soft-wrapped by the terminal are
    /// re-wrapped at the new width, as xterm.js does, so the snapshot stays what a widget that
    /// had stayed attached would show.
    pub fn resize(&mut self, size: TermSize) {
        self.term.resize(size);
    }

    /// The current size.
    pub fn size(&self) -> TermSize {
        let grid = self.term.grid();
        let clamp = |n: usize| u16::try_from(n).unwrap_or(u16::MAX);
        TermSize::new(clamp(grid.columns()), clamp(grid.screen_lines()))
    }

    /// Whether the alternate screen is on.
    pub fn alternate_screen(&self) -> bool {
        self.term.mode().contains(TermMode::ALT_SCREEN)
    }

    /// The bytes that repaint this terminal on a reset one of the same size. Takes `&mut` to
    /// read the main screen under the alternate one; the state is the same afterwards.
    pub fn snapshot(&mut self) -> Snapshot {
        let alternate_screen = self.alternate_screen();
        let (text, history_lines) = snapshot::write_snapshot(&mut self.term);
        Snapshot {
            bytes: text.into_bytes(),
            size: self.size(),
            alternate_screen,
            history_lines,
        }
    }

    /// The visible rows as text, with the cursor.
    pub fn screen(&self) -> ScreenText {
        let grid = self.term.grid();
        let columns = grid.columns();
        let rows = (0..grid.screen_lines())
            .map(|line| {
                let row = &grid[Line(line as i32)];
                let mut text = String::with_capacity(columns);
                write_cells(row, row.len().min(columns), &mut text);
                text.truncate(text.trim_end().len());
                text
            })
            .collect();
        let point = grid.cursor.point;
        ScreenText {
            rows,
            cursor_row: u16::try_from(point.line.0).unwrap_or(0),
            cursor_col: u16::try_from(point.column.0).unwrap_or(u16::MAX),
            cursor_visible: self.term.mode().contains(TermMode::SHOW_CURSOR),
            alternate_screen: self.alternate_screen(),
        }
    }

    /// The text of the cursor's line from its start up to the cursor, the rows soft-wrapped
    /// into it included (a prompt a narrow terminal wrapped), for the busy check's prompt test
    /// ([`crate::session::Busy`]). Read from the cells, so wide characters and the pending wrap
    /// of a full row are counted as drawn. `None` when no prompt can be read: the alternate
    /// screen is on, or something is drawn at or after the cursor on its line (text typed
    /// before the cursor was moved back, a line that wraps on).
    pub fn before_cursor(&self) -> Option<String> {
        if self.alternate_screen() {
            return None;
        }
        let grid = self.term.grid();
        let columns = grid.columns();
        let cursor = &grid.cursor;
        let line = cursor.point.line;
        // After a row's last cell is written the cursor stays on it, the wrap pending: that
        // cell is before the cursor.
        let end = (cursor.point.column.0 + usize::from(cursor.input_needs_wrap)).min(columns);
        let wraps = |row: &Row<Cell>| row[Column(columns - 1)].flags.contains(Flags::WRAPLINE);
        let row = &grid[line];
        if wraps(row) || (end..columns).any(|c| !style::holds_no_text(&row[Column(c)])) {
            return None;
        }
        let mut first = line.0;
        while first > grid.topmost_line().0 && wraps(&grid[Line(first - 1)]) {
            first -= 1;
        }
        let mut text = String::new();
        for at in first..line.0 {
            write_cells(&grid[Line(at)], columns, &mut text);
        }
        write_cells(row, end, &mut text);
        Some(text)
    }

    /// Takes the answers the terminal owes the program since the last call (device
    /// attributes, cursor position reports), oldest first. The emulator never writes them
    /// itself: a widget's xterm.js answers the same queries, and only the session knows
    /// whether one is attached.
    pub fn take_replies(&mut self) -> Vec<u8> {
        self.replies
            .0
            .lock()
            .map(|mut pending| std::mem::take(&mut *pending))
            .unwrap_or_default()
    }
}

/// Writes the text of a row's first `end` cells; the spacer cells of wide characters write
/// nothing, so the text has each character once.
fn write_cells(row: &Row<Cell>, end: usize, out: &mut String) {
    for column in 0..end.min(row.len()) {
        let cell = &row[Column(column)];
        if !cell
            .flags
            .intersects(Flags::WIDE_CHAR_SPACER | Flags::LEADING_WIDE_CHAR_SPACER)
        {
            style::write_cell_text(cell, out);
        }
    }
}
