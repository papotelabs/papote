//! The placing functions, the same as the view's (shared/layout.ts): a tool can run with no dashboard open, so the backend places panels too (wiki:
//! Dashboard plugin › Tools for the Assistant). shared/layout-cases.json tests both.

use crate::model::{COLUMNS, Height, MAX_ROW};
use std::collections::HashSet;

/// What placing needs of a panel.
#[derive(Debug, Clone, PartialEq)]
pub struct Cell {
    pub id: String,
    pub width: u32,
    pub height: Height,
    pub column: u32,
    pub row: u32,
}

/// A run of cells no panel takes, from 1.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Slot {
    pub row: u32,
    pub rows: u32,
    pub column: u32,
    pub columns: u32,
}

fn reading(a: &Cell, b: &Cell) -> std::cmp::Ordering {
    (a.row, a.column).cmp(&(b.row, b.column))
}

/// Which cells are taken, by (row, column), both from 1.
#[derive(Default)]
struct Cells {
    taken: HashSet<(u32, u32)>,
    last: u32,
}

impl Cells {
    fn is_free(&self, row: u32, column: u32) -> bool {
        !self.taken.contains(&(row, column))
    }

    fn fits(&self, width: u32, height: Height, row: u32, column: u32) -> bool {
        (0..height.rows()).all(|down| (0..width).all(|across| self.is_free(row + down, column + across)))
    }

    fn take(&mut self, c: &Cell) {
        for down in 0..c.height.rows() {
            for across in 0..c.width {
                self.taken.insert((c.row + down, c.column + across));
            }
        }
        self.last = self.last.max(c.row + c.height.rows() - 1);
    }
}

fn within_grid(column: u32, width: u32) -> u32 {
    column.min(COLUMNS + 1 - width.min(COLUMNS)).max(1)
}

fn sorted(mut cells: Vec<Cell>) -> Vec<Cell> {
    cells.sort_by(reading);
    cells
}

/// The panel `fixed` stays; every other, in reading order, goes down until it is clear. Refused
/// when a panel would start below [`MAX_ROW`], which the file's reader would not accept.
fn settle(cells: Vec<Cell>, fixed: &str) -> Result<Vec<Cell>, String> {
    let (first, mut rest): (Vec<Cell>, Vec<Cell>) = cells.into_iter().partition(|c| c.id == fixed);
    rest.sort_by(reading);
    let mut taken = Cells::default();
    let settled = first
        .into_iter()
        .chain(rest)
        .map(|c| {
            let column = within_grid(c.column, c.width);
            let mut row = c.row;
            while !taken.fits(c.width, c.height, row, column) {
                row += 1;
            }
            if row > MAX_ROW {
                return Err(format!("There is no room: a panel would go below row {MAX_ROW}."));
            }
            let put = Cell { column, row, ..c };
            taken.take(&put);
            Ok(put)
        })
        .collect::<Result<Vec<Cell>, String>>()?;
    Ok(sorted(settled))
}

/// The width a panel gets on a slot `columns` wide (`None`: its own), inside the grid.
pub fn width_in_slot(width: u32, columns: Option<u32>) -> u32 {
    width.min(columns.unwrap_or(width)).clamp(1, COLUMNS)
}

/// Puts `cell` with its top-left on (`row`, `column`), as wide as `columns` at most. Refused when
/// the panels it pushes down would pass [`MAX_ROW`].
pub fn place(cells: &[Cell], cell: &Cell, row: u32, column: u32, columns: Option<u32>) -> Result<Vec<Cell>, String> {
    let put = Cell {
        width: width_in_slot(cell.width, columns),
        column,
        row,
        ..cell.clone()
    };
    let mut all: Vec<Cell> = cells.iter().filter(|c| c.id != cell.id).cloned().collect();
    all.push(put);
    settle(all, &cell.id)
}

/// Changes a panel's size where it stands; the panels it now reaches move down. Refused when
/// they would pass [`MAX_ROW`].
pub fn resize(cells: &[Cell], id: &str, width: Option<u32>, height: Option<Height>) -> Result<Vec<Cell>, String> {
    let all = cells
        .iter()
        .map(|c| {
            if c.id == id {
                Cell {
                    width: width.unwrap_or(c.width),
                    height: height.unwrap_or(c.height),
                    ..c.clone()
                }
            } else {
                c.clone()
            }
        })
        .collect();
    settle(all, id)
}

fn free_runs(taken: &Cells, row: u32) -> Vec<(u32, u32)> {
    let mut runs = Vec::new();
    let mut column = 1;
    while column <= COLUMNS {
        if !taken.is_free(row, column) {
            column += 1;
            continue;
        }
        let first = column;
        while column <= COLUMNS && taken.is_free(row, column) {
            column += 1;
        }
        runs.push((first, column - first));
    }
    runs
}

/// The empty runs of cells, joined across rows when they line up, and a full row after the last
/// when the last is full; on a narrow page only that row.
pub fn empty_slots(cells: &[Cell], narrow: bool) -> Vec<Slot> {
    let mut taken = Cells::default();
    for c in cells {
        taken.take(c);
    }
    let after = Slot {
        row: taken.last + 1,
        rows: 1,
        column: 1,
        columns: COLUMNS,
    };
    if narrow {
        return vec![after];
    }
    let mut slots: Vec<Slot> = Vec::new();
    for row in 1..=taken.last {
        for (column, columns) in free_runs(&taken, row) {
            match slots.iter_mut().find(|s| s.row + s.rows == row && s.column == column && s.columns == columns) {
                Some(above) => above.rows += 1,
                None => slots.push(Slot { row, rows: 1, column, columns }),
            }
        }
    }
    if !slots.iter().any(|s| s.row + s.rows - 1 == taken.last) {
        slots.push(after);
    }
    slots
}

/// The first empty run a panel of `width` fits in, else the row after the last.
pub fn first_slot_for(cells: &[Cell], width: u32) -> Slot {
    let last = cells.iter().map(|c| c.row + c.height.rows() - 1).max().unwrap_or(0);
    empty_slots(cells, false).into_iter().find(|s| s.columns >= width).unwrap_or(Slot {
        row: last + 1,
        rows: 1,
        column: 1,
        columns: COLUMNS,
    })
}

#[cfg(test)]
mod tests;
