//! The pen: the attributes a cell is drawn with, and the SGR and OSC 8 sequences that set them.
//!
//! The snapshot writes cells in order and only sends a sequence when the pen changes. Every
//! change is written as a full SGR (`0;…`), never as a diff of the previous pen: a diff that
//! forgets to clear one attribute would colour the rest of the screen, and a full SGR is a few
//! bytes longer only where colours change.

use alacritty_terminal::term::cell::{Cell, Flags, Hyperlink};
use alacritty_terminal::vte::ansi::{Color, NamedColor};
use std::fmt::Write as _;

/// Flags that change how a cell is drawn. `WRAPLINE` and the wide-character flags are the
/// row's layout, written as text and line breaks, not as SGR.
const STYLE_FLAGS: Flags = Flags::BOLD
    .union(Flags::DIM)
    .union(Flags::ITALIC)
    .union(Flags::ALL_UNDERLINES)
    .union(Flags::INVERSE)
    .union(Flags::HIDDEN)
    .union(Flags::STRIKEOUT);

/// Flags that make a space visible: an inverse, underlined or struck-out space is drawn.
const VISIBLE_ON_SPACE: Flags = Flags::INVERSE
    .union(Flags::ALL_UNDERLINES)
    .union(Flags::STRIKEOUT);

/// The attributes of one cell, or of the cursor's template (what the next character gets).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Pen {
    fg: Color,
    bg: Color,
    flags: Flags,
    underline_color: Option<Color>,
    hyperlink: Option<Hyperlink>,
}

impl Default for Pen {
    fn default() -> Self {
        Self {
            fg: Color::Named(NamedColor::Foreground),
            bg: Color::Named(NamedColor::Background),
            flags: Flags::empty(),
            underline_color: None,
            hyperlink: None,
        }
    }
}

impl Pen {
    /// The pen a cell was drawn with.
    pub(super) fn of(cell: &Cell) -> Self {
        Self {
            fg: cell.fg,
            bg: cell.bg,
            flags: cell.flags & STYLE_FLAGS,
            underline_color: cell.underline_color(),
            hyperlink: cell.hyperlink(),
        }
    }

    /// Writes what turns the terminal's pen from `self` into `next`.
    pub(super) fn switch_to(&self, next: &Pen, out: &mut String) {
        if self.sgr_differs(next) {
            next.write_sgr(out);
        }
        if self.hyperlink != next.hyperlink {
            write_hyperlink(next.hyperlink.as_ref(), out);
        }
    }

    fn sgr_differs(&self, other: &Pen) -> bool {
        self.fg != other.fg
            || self.bg != other.bg
            || self.flags != other.flags
            || self.underline_color != other.underline_color
    }

    /// Writes the whole pen as one SGR that starts from a reset.
    fn write_sgr(&self, out: &mut String) {
        out.push_str("\x1b[0");
        let flags = self.flags;
        for (flag, code) in [
            (Flags::BOLD, ";1"),
            (Flags::DIM, ";2"),
            (Flags::ITALIC, ";3"),
            (Flags::UNDERLINE, ";4"),
            (Flags::DOUBLE_UNDERLINE, ";4:2"),
            (Flags::UNDERCURL, ";4:3"),
            (Flags::DOTTED_UNDERLINE, ";4:4"),
            (Flags::DASHED_UNDERLINE, ";4:5"),
            (Flags::INVERSE, ";7"),
            (Flags::HIDDEN, ";8"),
            (Flags::STRIKEOUT, ";9"),
        ] {
            if flags.contains(flag) {
                out.push_str(code);
            }
        }
        write_color(self.fg, ColorSlot::Fg, out);
        write_color(self.bg, ColorSlot::Bg, out);
        if let Some(color) = self.underline_color {
            write_color(color, ColorSlot::Underline, out);
        }
        out.push('m');
    }
}

/// Whether a cell shows nothing: a space (or nothing) on the default background, with no
/// attribute that draws on a space. Such cells at the end of a row are not written, as a
/// terminal erasing a line leaves them.
pub(super) fn is_blank(cell: &Cell) -> bool {
    holds_no_text(cell) && cell.bg == Color::Named(NamedColor::Background)
}

/// Whether a cell holds nothing to read: as [`is_blank`], on any background. A prompt that
/// erases the rest of its line with a background set leaves such cells after the cursor.
pub(super) fn holds_no_text(cell: &Cell) -> bool {
    matches!(cell.c, ' ' | '\t' | '\0')
        && !cell.flags.intersects(VISIBLE_ON_SPACE)
        && cell.hyperlink().is_none()
        && cell.zerowidth().is_none()
}

/// Writes a cell's characters: its character and the zero-width ones combined with it. A tab
/// is stored in the cell where it started (for copying) but drew spaces, so it is a space here;
/// other control characters cannot be in a cell and would be run, not drawn, so they are too.
pub(super) fn write_cell_text(cell: &Cell, out: &mut String) {
    let c = if cell.c.is_control() { ' ' } else { cell.c };
    out.push(c);
    if let Some(zerowidth) = cell.zerowidth() {
        out.extend(zerowidth.iter().copied());
    }
}

#[derive(Clone, Copy)]
enum ColorSlot {
    Fg,
    Bg,
    Underline,
}

/// Writes `;<color>` for one slot; the default colour writes nothing, since the SGR starts
/// from a reset.
fn write_color(color: Color, slot: ColorSlot, out: &mut String) {
    // Foreground and background use `;` between the parts, which every terminal reads; the
    // underline colour (58) exists only in the `:` form.
    let (base, bright, extended) = match slot {
        ColorSlot::Fg => (30, 90, ";38;"),
        ColorSlot::Bg => (40, 100, ";48;"),
        ColorSlot::Underline => (0, 0, ";58:"),
    };
    let sep = if matches!(slot, ColorSlot::Underline) {
        ':'
    } else {
        ';'
    };
    let index = match color {
        Color::Named(named) => match ansi_index(named) {
            Some(index) => index,
            None => return,
        },
        Color::Indexed(index) => {
            let _ = write!(out, "{extended}5{sep}{index}");
            return;
        }
        Color::Spec(rgb) => {
            // The colon form has an empty colour-space part: `58:2::r:g:b`.
            let space = if sep == ':' { ":" } else { "" };
            let _ = write!(
                out,
                "{extended}2{sep}{space}{}{sep}{}{sep}{}",
                rgb.r, rgb.g, rgb.b
            );
            return;
        }
    };
    match (slot, index) {
        (ColorSlot::Underline, _) => {
            let _ = write!(out, "{extended}5:{index}");
        }
        (_, 0..=7) => {
            let _ = write!(out, ";{}", base + u16::from(index));
        }
        _ => {
            let _ = write!(out, ";{}", bright + u16::from(index - 8));
        }
    }
}

/// The palette index of a named colour, or `None` for the default foreground and background.
/// The dim and bright variants alacritty uses when drawing map to the colour they were set as.
fn ansi_index(named: NamedColor) -> Option<u8> {
    use NamedColor as N;
    let index = match named {
        N::Black | N::DimBlack => 0,
        N::Red | N::DimRed => 1,
        N::Green | N::DimGreen => 2,
        N::Yellow | N::DimYellow => 3,
        N::Blue | N::DimBlue => 4,
        N::Magenta | N::DimMagenta => 5,
        N::Cyan | N::DimCyan => 6,
        N::White | N::DimWhite => 7,
        N::BrightBlack => 8,
        N::BrightRed => 9,
        N::BrightGreen => 10,
        N::BrightYellow => 11,
        N::BrightBlue => 12,
        N::BrightMagenta => 13,
        N::BrightCyan => 14,
        N::BrightWhite => 15,
        N::Foreground | N::Background | N::Cursor | N::BrightForeground | N::DimForeground => {
            return None;
        }
    };
    Some(index)
}

/// Writes the OSC 8 that opens `link`, or closes the open one when `None`.
fn write_hyperlink(link: Option<&Hyperlink>, out: &mut String) {
    match link {
        Some(link) => {
            let _ = write!(out, "\x1b]8;id={};{}\x1b\\", link.id(), link.uri());
        }
        None => out.push_str("\x1b]8;;\x1b\\"),
    }
}
