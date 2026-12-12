//! `history_of`: CDP's navigation history read as the answer of `browser.history` and
//! `browser.navigate`, and the entry ids `navigate` moves between.

use crate::ops::history_of;
use serde_json::json;

#[test]
fn the_current_entry_names_the_page_and_its_neighbours_the_moves() {
    let list = json!({
        "currentIndex": 1,
        "entries": [
            { "id": 4, "url": "http://localhost/a", "title": "A" },
            { "id": 7, "url": "http://localhost/b", "title": "B" },
            { "id": 9, "url": "http://localhost/c", "title": "C" },
        ],
    });
    let (history, ids, current) = history_of(&list);
    assert_eq!(history.url, "http://localhost/b");
    assert_eq!(history.title, "B");
    assert!(history.can_go_back && history.can_go_forward);
    assert_eq!(ids, [4, 7, 9]);
    assert_eq!(current, 1);
}

#[test]
fn the_ends_of_the_list_allow_one_move_or_none() {
    let first = json!({ "currentIndex": 0, "entries": [{ "id": 1, "url": "u", "title": "" }, { "id": 2 }] });
    let (history, _, _) = history_of(&first);
    assert!(!history.can_go_back && history.can_go_forward);
    let only = json!({ "currentIndex": 0, "entries": [{ "id": 1, "url": "u", "title": "t" }] });
    let (history, _, _) = history_of(&only);
    assert!(!history.can_go_back && !history.can_go_forward);
}

#[test]
fn a_malformed_answer_reads_as_an_empty_history() {
    for list in [
        json!({}),
        json!({ "currentIndex": 5, "entries": [] }),
        json!({ "currentIndex": -1, "entries": "no" }),
    ] {
        let (history, ids, current) = history_of(&list);
        assert_eq!((history.url.as_str(), history.title.as_str()), ("", ""));
        assert!(!history.can_go_back && !history.can_go_forward);
        assert!(ids.is_empty());
        assert_eq!(current, 0);
    }
    // An index past the list falls back to the first entry, never out of bounds.
    let past = json!({ "currentIndex": 3, "entries": [{ "id": 1, "url": "u" }, { "id": 2 }] });
    let (history, _, current) = history_of(&past);
    assert_eq!((history.url.as_str(), current), ("u", 0));
    assert!(history.can_go_forward);
}
