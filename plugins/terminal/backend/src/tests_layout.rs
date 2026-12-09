//! The tab layout file in the data folder: a broken one, the cap on tabs, which ended tab makes room.

use crate::layout::{FILE, Layout, MAX_TABS, Tab};
use crate::tests::data_folder;
use serde_json::{Value, json};

#[test]
fn a_broken_or_hostile_layout_file_starts_empty_or_skips_entries() {
    let data = data_folder();
    std::fs::write(data.join(FILE), "{ not json").unwrap();
    assert!(Layout::open(&data).tabs().is_empty());
    std::fs::write(data.join(FILE), json!({ "version": 2, "tabs": [] }).to_string()).unwrap();
    assert!(Layout::open(&data).tabs().is_empty());

    let good = json!({ "session": "t_1", "profile": "cmd", "cwd": "C:\\" });
    let tabs = json!([good, good, { "session": "t_2" }, { "session": "", "profile": "cmd", "cwd": "C:\\" },
        { "session": "x".repeat(5000), "profile": "cmd", "cwd": "C:\\" }, 42,
        { "session": "t_3", "profile": "cmd", "cwd": "C:\\", "name": "n".repeat(200) }]);
    std::fs::write(data.join(FILE), json!({ "version": 1, "tabs": tabs }).to_string()).unwrap();
    let layout = Layout::open(&data);
    assert_eq!(layout.tabs().iter().map(|t| t.session.as_str()).collect::<Vec<_>>(), ["t_1", "t_3"]);
    assert_eq!(layout.tabs()[1].name.as_ref().unwrap().chars().count(), 60);

    let many: Vec<Value> = (0..100).map(|i| json!({ "session": format!("t_{i}"), "profile": "cmd", "cwd": "C:\\" })).collect();
    std::fs::write(data.join(FILE), json!({ "version": 1, "tabs": many }).to_string()).unwrap();
    let layout = Layout::open(&data);
    assert_eq!(layout.tabs().len(), MAX_TABS);
    assert_eq!(layout.tabs()[0].session, "t_36", "the newest are kept");
}

#[test]
fn the_layout_keeps_at_most_max_tabs() {
    let data = data_folder();
    let mut layout = Layout::open(&data);
    for i in 0..(MAX_TABS + 3) {
        layout.add(tab(&format!("t_{i}")));
    }
    assert_eq!(layout.tabs().len(), MAX_TABS);
    // Each was just created, so runs: none is dropped for a newer one.
    assert_eq!(layout.tabs()[0].session, "t_0");
    // Read again (no session listed yet), the oldest makes room.
    let mut layout = Layout::open(&data);
    assert!(layout.add(tab("t_new")));
    assert_eq!(layout.tabs()[0].session, "t_1");
}

fn tab(session: &str) -> Tab {
    Tab { session: session.into(), profile: "cmd".into(), name: None, cwd: "C:\\".into(), conversation: None }
}

#[test]
fn a_full_layout_drops_the_oldest_ended_tab_never_a_running_one() {
    let data = data_folder();
    let mut layout = Layout::open(&data);
    for i in 0..MAX_TABS {
        layout.add(tab(&format!("t_{i}")));
    }
    // The core lists every session but t_5 (it ended with a server restart): t_5 makes room.
    let rows: Vec<Value> =
        (0..MAX_TABS).filter(|i| *i != 5).map(|i| json!({ "session": format!("t_{i}"), "profile": "cmd", "cwd": "C:\\", "state": "running" })).collect();
    layout.sync(&rows);
    assert!(layout.add(tab("t_new")));
    let kept: Vec<&str> = layout.tabs().iter().map(|t| t.session.as_str()).collect();
    assert_eq!(kept.len(), MAX_TABS);
    assert_eq!(kept[0], "t_0", "the oldest runs: it stays");
    assert!(!kept.contains(&"t_5") && kept.contains(&"t_new"));
    // Every tab's session runs: the new one is not kept rather than a running one dropped.
    assert!(!layout.add(tab("t_more")));
    assert!(layout.find("t_more").is_none() && layout.find("t_0").is_some());
    layout.replace("t_absent", tab("t_more2"));
    assert!(layout.find("t_more2").is_none() && layout.tabs().len() == MAX_TABS);
}
