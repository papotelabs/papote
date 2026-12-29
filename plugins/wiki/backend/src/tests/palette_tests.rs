//! The Ctrl K provider (`links::palette`): `limit`, `more`, the best pages first and `detail`.

use serde_json::{Value, json};

use super::Fixture;
use crate::doc::DocDetails;
use crate::links::palette;

/// Adds a page and answers its id.
fn page(fixture: &mut Fixture, name: &str, dir: &str, description: &str, text: &str) -> String {
    let details = DocDetails {
        name: name.to_owned(),
        description: description.to_owned(),
        dir: dir.to_owned(),
        sources: Vec::new(),
        documentation: text.to_owned(),
    };
    fixture.store.create(details).expect("a valid page").doc.id().to_string()
}

/// The provider's answer with `searchMaxResults` at `max`.
fn ask(fixture: &mut Fixture, query: &str, limit: Value, max: usize) -> Value {
    let params = json!({ "workspace": "dev", "query": query, "seq": 1, "limit": limit });
    palette(&mut fixture.store, &params, max).expect("an answer")
}

fn counts(answer: &Value) -> (usize, u64) {
    (answer["results"].as_array().expect("results").len(), answer["more"].as_u64().expect("more"))
}

#[test]
fn the_limit_is_honoured_from_1_to_100_and_more_counts_the_pages_left_out() {
    let mut fixture = Fixture::new();
    for n in 1..=5 {
        page(&mut fixture, &format!("Run {n}"), "", "", "");
    }

    assert_eq!(counts(&ask(&mut fixture, "run", json!(2), 50)), (2, 3));
    assert_eq!(counts(&ask(&mut fixture, "run", json!(100), 50)), (5, 0));
    assert_eq!(counts(&ask(&mut fixture, "run", json!(0), 50)), (1, 4), "under 1 is 1");
    assert_eq!(counts(&ask(&mut fixture, "run", json!(1000), 50)), (5, 0), "over 100 is 100");
    assert_eq!(counts(&ask(&mut fixture, "run", Value::Null, 50)), (5, 0), "not given");
    assert_eq!(counts(&ask(&mut fixture, "nothing", json!(8), 50)), (0, 0));
}

#[test]
fn the_search_max_results_setting_caps_the_limit_and_more_stays_true() {
    let mut fixture = Fixture::new();
    for n in 1..=5 {
        page(&mut fixture, &format!("Run {n}"), "", "", "");
    }

    assert_eq!(counts(&ask(&mut fixture, "run", json!(100), 2)), (2, 3));
}

#[test]
fn the_best_pages_are_the_ones_kept_when_the_limit_cuts() {
    let mut fixture = Fixture::new();
    page(&mut fixture, "The runner", "", "", "");
    page(&mut fixture, "Overview", "", "How to run it.", "");
    let book = page(&mut fixture, "Run book", "", "", "");

    let one = ask(&mut fixture, " RUN ", json!(1), 50);
    let all = ask(&mut fixture, "run", json!(8), 50);

    assert_eq!(
        (one["results"][0]["id"].as_str(), one["results"][0]["score"].as_f64()),
        (Some(book.as_str()), Some(0.9))
    );
    assert_eq!(counts(&one), (1, 2));
    let order: Vec<(&str, f64)> = all["results"]
        .as_array()
        .expect("results")
        .iter()
        .map(|r| (r["title"].as_str().expect("a title"), r["score"].as_f64().expect("a score")))
        .collect();
    assert_eq!(order, [("Run book", 0.9), ("The runner", 0.8), ("Overview", 0.6)]);
}

#[test]
fn detail_is_the_folder_then_a_line_of_what_matched() {
    let mut fixture = Fixture::new();
    page(&mut fixture, "Runner", "tools", "Starts the workspace's scripts.", "");
    page(&mut fixture, "Git", "plugins/git", "", "Each conversation may get a worktree\nof its own.");
    page(&mut fixture, "Ending", "", "", "How a worktree ends.");
    page(&mut fixture, "Worktree list", "", "", "");

    let by_name = ask(&mut fixture, "runner", json!(8), 50);
    let by_text = ask(&mut fixture, "worktree", json!(8), 50);

    assert_eq!(by_name["results"][0]["detail"], "tools · Starts the workspace's scripts.");
    let details: Vec<(&str, Option<&str>)> = by_text["results"]
        .as_array()
        .expect("results")
        .iter()
        .map(|r| (r["title"].as_str().expect("a title"), r["detail"].as_str()))
        .collect();
    assert_eq!(
        details,
        [
            ("Worktree list", None),
            ("Git", Some("plugins/git · Each conversation may get a worktree of its own.")),
            ("Ending", Some("How a worktree ends.")),
        ]
    );
}
