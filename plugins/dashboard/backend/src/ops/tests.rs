use super::*;
use crate::model::{Book, Dashboard, Height, Panel};
use serde_json::json;

fn panel(id: &str, kind: &str, width: u32, height: Height, column: u32, row: u32, config: Value) -> Panel {
    let (plugin, panel) = kind.split_once('.').unwrap();
    Panel {
        id: id.into(),
        plugin: plugin.into(),
        panel: panel.into(),
        title: id.into(),
        width,
        height,
        column,
        row,
        config: config.as_object().cloned().unwrap(),
    }
}

fn todos(items: &[(&str, bool)]) -> Value {
    json!({ "items": items.iter().map(|(t, d)| json!({ "id": format!("t_{t}"), "text": t, "done": d })).collect::<Vec<_>>() })
}

fn book() -> Book {
    Book {
        dashboards: vec![
            Dashboard {
                id: "d_one".into(),
                name: "Dashboard".into(),
                icon: "kanban".into(),
                panels: vec![
                    panel("p_runs", "runner.runs", 2, Height::Rows(3), 1, 1, json!({})),
                    panel("p_todo", "dashboard.todos", 1, Height::Rows(3), 3, 1, todos(&[("a", true), ("b", false)])),
                ],
            },
            Dashboard {
                id: "d_two".into(),
                name: "Dashboard 2".into(),
                icon: "house".into(),
                panels: vec![],
            },
        ],
    }
}

#[test]
fn a_new_dashboard_takes_the_next_free_number_and_the_limit_holds() {
    let mut b = book();
    let d = create_dashboard(&mut b, None, None, &Limits::default()).unwrap();
    assert_eq!(d.name, "Dashboard 3");
    assert!(d.id.starts_with("d_"));
    let small = Limits {
        max_dashboards: 3,
        ..Limits::default()
    };
    assert!(create_dashboard(&mut b, Some("More"), None, &small).unwrap_err().contains("the most"));
}

#[test]
fn deleting_counts_panels_and_todo_items_and_keeps_the_last() {
    let mut b = book();
    assert_eq!(delete_dashboard(&mut b, "d_one").unwrap(), (2, 2));
    assert!(delete_dashboard(&mut b, "d_two").unwrap_err().contains("only dashboard"));
}

#[test]
fn the_order_must_name_every_dashboard_once() {
    let mut b = book();
    order_dashboards(&mut b, &["d_two".into(), "d_one".into()]).unwrap();
    assert_eq!(b.dashboards[0].id, "d_two");
    assert!(order_dashboards(&mut b, &["d_two".into()]).is_err());
}

#[test]
fn a_panel_moves_to_another_dashboard_whole_and_once() {
    let mut b = book();
    let p = transfer_panel(&mut b, "p_todo", "d_two", &Limits::default()).unwrap();
    assert_eq!((p.id.as_str(), p.column, p.row, p.width), ("p_todo", 1, 1, 1));
    assert_eq!(b.dashboards[0].panels.iter().map(|p| p.id.as_str()).collect::<Vec<_>>(), ["p_runs"]);
    assert_eq!(
        b.dashboards[1].panels[0].config["items"].as_array().unwrap().len(),
        2,
        "its todo list goes with it"
    );
    // Next to what is there already, on the first slot it fits.
    let p = transfer_panel(&mut b, "p_runs", "d_two", &Limits::default()).unwrap();
    assert_eq!((p.column, p.row), (2, 1));
    assert!(b.dashboards[0].panels.is_empty());
    assert!(transfer_panel(&mut b, "p_runs", "d_two", &Limits::default()).unwrap_err().contains("already"));
    assert!(
        transfer_panel(&mut b, "p_runs", "d_none", &Limits::default())
            .unwrap_err()
            .contains("No dashboard")
    );
    assert!(transfer_panel(&mut b, "p_none", "d_one", &Limits::default()).unwrap_err().contains("No panel"));
    let full = Limits {
        max_panels: 0,
        ..Limits::default()
    };
    assert!(transfer_panel(&mut b, "p_runs", "d_one", &full).unwrap_err().contains("the most"));
    assert_eq!(b.dashboards[1].panels.len(), 2, "a refused move changes nothing");
}

#[test]
fn adding_a_panel_puts_it_on_the_first_slot_it_fits() {
    let mut b = book();
    let new = NewPanel {
        plugin: "dashboard".into(),
        panel: "note".into(),
        title: "Note".into(),
        width: 1,
        height: Height::Fit,
        at: None,
    };
    let p = add_panel(&mut b, "d_one", new, &Limits::default()).unwrap();
    assert_eq!((p.column, p.row), (4, 1));
    let bad = NewPanel {
        plugin: "dashboard".into(),
        panel: "clock".into(),
        title: "Clock".into(),
        width: 1,
        height: Height::Fit,
        at: None,
    };
    assert!(add_panel(&mut b, "d_one", bad, &Limits::default()).unwrap_err().contains("no panel"));
    let full = Limits {
        max_panels: 3,
        ..Limits::default()
    };
    let more = NewPanel {
        plugin: "dashboard".into(),
        panel: "note".into(),
        title: "Note".into(),
        width: 1,
        height: Height::Fit,
        at: None,
    };
    assert!(add_panel(&mut b, "d_one", more, &full).unwrap_err().contains("the most"));
}

#[test]
fn moving_and_resizing_push_the_others_down_and_answer_who_moved() {
    let mut b = book();
    let moved = move_panel(&mut b, "p_todo", 1, 1).unwrap();
    let ids: Vec<&str> = moved.iter().map(|m| m["id"].as_str().unwrap()).collect();
    assert_eq!(ids, ["p_todo", "p_runs"]);
    let runs = &b.dashboards[0].panels.iter().find(|p| p.id == "p_runs").unwrap();
    assert_eq!((runs.column, runs.row), (1, 4));
    let resized = resize_panel(&mut b, "p_todo", 4, Height::Fit).unwrap();
    assert_eq!(resized[0]["id"], "p_todo");
    assert!(resize_panel(&mut b, "p_none", 1, Height::Fit).is_err());
}

#[test]
fn a_move_onto_a_taken_cell_of_the_last_row_is_refused_and_changes_nothing() {
    let mut b = book();
    b.dashboards[1]
        .panels
        .push(panel("p_low", "runner.runs", 1, Height::Rows(1), 1, model::MAX_ROW, json!({})));
    b.dashboards[1].panels.push(panel("p_high", "runner.runs", 1, Height::Rows(1), 3, 1, json!({})));
    let before = b.clone();
    let e = move_panel(&mut b, "p_high", 1, model::MAX_ROW).unwrap_err();
    assert!(e.contains("no room"), "{e}");
    assert_eq!(b, before);
    assert!(resize_panel(&mut b, "p_low", 1, Height::Rows(2)).is_ok());
}

#[test]
fn removing_a_todos_panel_counts_its_items() {
    let mut b = book();
    assert_eq!(remove_panel(&mut b, "p_todo").unwrap(), 2);
    assert_eq!(remove_panel(&mut b, "p_runs").unwrap(), 0);
}

#[test]
fn the_todo_operations_change_one_list() {
    let mut b = book();
    let l = Limits::default();
    let item = todo_add(&mut b, "p_todo", "  c  ", &l).unwrap();
    assert_eq!(item["text"], "c");
    let id = item["id"].as_str().unwrap().to_owned();
    todo_check(&mut b, "p_todo", &id, true).unwrap();
    assert_eq!(todo_clear_done(&mut b, "p_todo").unwrap(), 2);
    todo_remove(&mut b, "p_todo", "t_b").unwrap();
    assert_eq!(b.dashboards[0].panels[1].config["items"], json!([]));
    assert!(todo_add(&mut b, "p_runs", "x", &l).unwrap_err().contains("not a Todos panel"));
    assert!(todo_add(&mut b, "p_todo", "   ", &l).is_err());
}

#[test]
fn a_list_over_the_config_limit_refuses_the_add_with_the_limit_named() {
    let mut b = book();
    let tiny = Limits {
        max_config_kb: 1,
        ..Limits::default()
    };
    let long = "x".repeat(600);
    todo_add(&mut b, "p_todo", &long, &tiny).unwrap();
    let e = todo_add(&mut b, "p_todo", &long, &tiny).unwrap_err();
    assert!(e.starts_with("Not added: Too large") && e.contains("1 KB at most"), "{e}");
}

#[test]
fn a_list_over_a_lowered_limit_still_ticks_removes_and_clears() {
    let mut b = book();
    let long = "x".repeat(900);
    for _ in 0..2 {
        todo_add(&mut b, "p_todo", &long, &Limits::default()).unwrap();
    }
    // The list is now over 1 KB: shrinking it takes no limit at all.
    assert!(model::config_bytes(&b.dashboards[0].panels[1].config) > 1024);
    todo_check(&mut b, "p_todo", "t_b", true).unwrap();
    todo_check(&mut b, "p_todo", "t_b", false).unwrap();
    todo_remove(&mut b, "p_todo", "t_b").unwrap();
    assert_eq!(todo_clear_done(&mut b, "p_todo").unwrap(), 1);
}

#[test]
fn a_note_over_a_lowered_limit_may_shrink_but_not_grow() {
    let mut b = book();
    b.dashboards[1].panels.push(panel("p_note", "dashboard.note", 2, Height::Fit, 1, 1, json!({})));
    write_note(&mut b, "p_note", &"x".repeat(3000), &Limits::default()).unwrap();
    let tiny = Limits {
        max_config_kb: 1,
        ..Limits::default()
    };
    write_note(&mut b, "p_note", &"x".repeat(2000), &tiny).unwrap();
    let e = write_note(&mut b, "p_note", &"x".repeat(2500), &tiny).unwrap_err();
    assert!(e.starts_with("Too large"), "{e}");
}

#[test]
fn huge_settings_are_held_to_their_maximum_and_never_overflow() {
    let mut l = Limits::default();
    l.apply(&json!({ "maxConfigKB": u64::MAX, "maxPanels": 5_000_000_000u64, "maxDashboards": 0 }));
    assert_eq!(l.max_config_kb, MAX_CONFIG_KB);
    assert_eq!(l.max_panels, MAX_PANELS);
    assert_eq!(l.max_dashboards, 9);
    assert_eq!(l.max_config_bytes(), MAX_CONFIG_KB * 1024);
}

#[test]
fn a_note_over_the_limit_is_refused() {
    let mut b = book();
    b.dashboards[1].panels.push(panel("p_note", "dashboard.note", 2, Height::Fit, 1, 1, json!({})));
    let l = Limits {
        max_config_kb: 1,
        ..Limits::default()
    };
    assert_eq!(write_note(&mut b, "p_note", "# Hi", &l).unwrap(), 4);
    assert!(write_note(&mut b, "p_note", &"x".repeat(2000), &l).unwrap_err().contains("Too large"));
}

#[test]
fn saving_a_dashboard_checks_its_limits_and_ids() {
    let mut b = book();
    let l = Limits::default();
    let mut d = b.dashboards[1].clone();
    d.panels.push(panel("p_runs", "runner.runs", 1, Height::Fit, 1, 1, json!({})));
    assert!(save_dashboard(&mut b, d, &l).unwrap_err().contains("taken"));
    let mut d = b.dashboards[1].clone();
    d.panels
        .push(panel("p_big", "runner.runs", 1, Height::Fit, 1, 1, json!({ "x": "y".repeat(20_000) })));
    assert!(save_dashboard(&mut b, d, &l).unwrap_err().contains("Too large"));
    let new = Dashboard {
        id: "d_new".into(),
        name: "New".into(),
        icon: "house".into(),
        panels: vec![],
    };
    save_dashboard(&mut b, new, &l).unwrap();
    assert_eq!(b.dashboards.len(), 3);
}
