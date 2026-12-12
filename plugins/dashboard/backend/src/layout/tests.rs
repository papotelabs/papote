//! Runs shared/layout-cases.json, the table the view's tests run too (test/layout.test.ts).
//! The backend does not move panels by `before`, `step`, `remove` or "remove a slot's rows": those
//! cases are the view's.

use super::*;
use serde_json::Value;

const CASES: &str = include_str!("../../../shared/layout-cases.json");

/// A panel that may have no place yet (`at`: its row and column).
struct Loose {
    id: String,
    width: u32,
    height: Height,
    at: Option<(u32, u32)>,
}

/// Every panel with its place, in reading order: those without one follow one another, each on
/// the first cells free after the one before. (How a case's panels start; the backend never needs it.)
fn placed(items: &[Loose]) -> Vec<Cell> {
    let mut taken = Cells::default();
    let mut out = Vec::new();
    for l in items {
        if let Some((row, column)) = l.at {
            let c = Cell {
                id: l.id.clone(),
                width: l.width,
                height: l.height,
                column,
                row,
            };
            taken.take(&c);
            out.push(c);
        }
    }
    let (mut row, mut column) = (1, 1);
    for l in items.iter().filter(|l| l.at.is_none()) {
        while column + l.width - 1 > COLUMNS || !taken.fits(l.width, l.height, row, column) {
            if column + l.width > COLUMNS {
                row += 1;
                column = 1;
            } else {
                column += 1;
            }
        }
        let c = Cell {
            id: l.id.clone(),
            width: l.width,
            height: l.height,
            column,
            row,
        };
        taken.take(&c);
        out.push(c);
        column += l.width;
    }
    sorted(out)
}

fn height(v: &Value) -> Height {
    Height::parse(v).expect("a height")
}

fn loose(v: &Value) -> Loose {
    let at = match (v["row"].as_u64(), v["column"].as_u64()) {
        (Some(r), Some(c)) => Some((r as u32, c as u32)),
        _ => None,
    };
    Loose {
        id: v["id"].as_str().unwrap().into(),
        width: v["width"].as_u64().unwrap() as u32,
        height: height(&v["height"]),
        at,
    }
}

fn slot(v: &Value) -> Slot {
    let n = |k: &str| v[k].as_u64().unwrap() as u32;
    Slot {
        row: n("row"),
        rows: n("rows"),
        column: n("column"),
        columns: n("columns"),
    }
}

fn places(cells: &[Cell]) -> Vec<String> {
    cells.iter().map(|c| format!("{}@{},{}", c.id, c.row, c.column)).collect()
}

fn cell(id: &str, row: u32, column: u32) -> Cell {
    Cell {
        id: id.into(),
        width: 1,
        height: Height::Rows(1),
        column,
        row,
    }
}

#[test]
fn a_panel_pushed_past_the_last_row_is_refused_and_one_on_it_is_not() {
    let low = cell("low", MAX_ROW, 1);
    let high = cell("high", 3, 1);
    let cells = [low, high.clone()];
    let e = place(&cells, &high, MAX_ROW, 1, None).unwrap_err();
    assert!(e.contains("no room"), "{e}");
    // Beside it, nothing is pushed: the last row itself is fine.
    assert_eq!(
        places(&place(&cells, &high, MAX_ROW, 2, None).unwrap()),
        [format!("low@{MAX_ROW},1"), format!("high@{MAX_ROW},2")]
    );
    assert!(resize(&[cell("a", MAX_ROW, 1), cell("b", MAX_ROW, 2)], "a", Some(2), None).is_err());
}

#[test]
fn the_shared_cases_hold() {
    let table: Value = serde_json::from_str(CASES).unwrap();
    let cases = table["cases"].as_array().unwrap();
    assert!(cases.len() > 10);
    for case in cases {
        let name = case["name"].as_str().unwrap();
        let start = placed(&case["panels"].as_array().unwrap().iter().map(loose).collect::<Vec<_>>());
        let op = &case["op"];
        let id = op["id"].as_str().unwrap_or_default();
        let result = match op["kind"].as_str().unwrap() {
            "placed" | "first" => Ok(start.clone()),
            "place" => {
                let l = loose(&op["panel"]);
                let cell = Cell {
                    id: l.id,
                    width: l.width,
                    height: l.height,
                    column: 1,
                    row: 1,
                };
                let columns = op["columns"].as_u64().map(|n| n as u32);
                place(
                    &start,
                    &cell,
                    op["row"].as_u64().unwrap() as u32,
                    op["column"].as_u64().unwrap() as u32,
                    columns,
                )
            }
            "resize" => resize(&start, id, op["width"].as_u64().map(|n| n as u32), Some(height(&op["height"]))),
            // Ops of the view's own placing (test/layout.test.ts); the backend has no such function.
            "step" | "remove" => continue,
            other => panic!("{name}: unknown op {other}"),
        };
        if case["refused"] == true {
            assert!(result.unwrap_err().contains("no room"), "{name}");
            continue;
        }
        let after = result.unwrap();
        let want: Vec<String> = case["places"].as_array().unwrap().iter().map(|p| p.as_str().unwrap().to_owned()).collect();
        assert_eq!(places(&after), want, "{name}");
        if let Some(slots) = case["slots"].as_array() {
            let want: Vec<Slot> = slots.iter().map(slot).collect();
            assert_eq!(empty_slots(&after, case["narrow"] == true), want, "{name}: slots");
        }
        if let Some(widths) = case["widths"].as_object() {
            for (id, w) in widths {
                assert_eq!(
                    after.iter().find(|c| &c.id == id).unwrap().width as u64,
                    w.as_u64().unwrap(),
                    "{name}: width of {id}"
                );
            }
        }
        if case["first"].is_object() {
            assert_eq!(
                first_slot_for(&after, op["width"].as_u64().unwrap() as u32),
                slot(&case["first"]),
                "{name}: first"
            );
        }
    }
}
