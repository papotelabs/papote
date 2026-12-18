use super::*;
use serde_json::json;

const ULID: &str = "01HZX3K9Q4M7T2B8C5D6E7F8G9";

fn id(n: u8) -> ConversationId {
    ConversationId::parse(&format!("c_{}{n}", &ULID[..ULID.len() - 1]))
        .unwrap_or_else(|e| panic!("{e}"))
}

/// Conversation `n` of workspace `dev`, titled `title`, with `tags`, last active at `updated`.
fn conv(n: u8, title: &str, tags: &[&str], updated: i64) -> Conversation {
    serde_json::from_value(json!({
        "id": id(n), "workspace": "dev", "title": title, "tags": tags, "state": "ended",
        "provider": "anthropic", "model": "m", "costMicros": 0,
        "createdAt": 1_800_000_000_000_i64, "updatedAt": updated,
    }))
    .unwrap_or_else(|e| panic!("{e}"))
}

fn list(all: Vec<Conversation>, input: Value) -> Value {
    let q = parse_list(&input).unwrap_or_else(|e| panic!("{e}"));
    serde_json::from_str(&listed(all, &q, &id(1))).unwrap_or_else(|e| panic!("{e}"))
}

fn ids(v: &Value) -> Vec<String> {
    v["conversations"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|c| c["id"].as_str().map(str::to_owned))
        .collect()
}

#[test]
fn newest_activity_first_with_each_ones_fields() {
    let mut worktree = conv(2, "Fix the runner", &["bug"], 30);
    worktree.working_folder = Some(Box::new(crate::conversation::WorkingFolder {
        plugin: "git".into(),
        path: ".papote/work/fix-the-runner".into(),
        label: "worktree papote/fix-the-runner".into(),
        details: None,
    }));
    let all = vec![conv(1, "Me", &[], 10), worktree, conv(3, "Old", &[], 5)];
    let v = list(all, Value::Null);
    assert_eq!(ids(&v), [id(2), id(1), id(3)].map(|i| i.to_string()));
    assert_eq!(v["total"], 3);
    assert_eq!(v["offset"], 0);
    assert!(v.get("next").is_none(), "{v}");
    let first = &v["conversations"][0];
    assert_eq!(first["title"], "Fix the runner");
    assert_eq!(first["tags"], json!(["bug"]));
    assert_eq!(first["state"], "ended");
    assert_eq!(first["created"], "2027-01-15T08:00:00.000Z");
    assert_eq!(first["lastActivity"], "1970-01-01T00:00:00.030Z");
    assert_eq!(
        first["workingFolder"],
        json!({ "path": ".papote/work/fix-the-runner", "label": "worktree papote/fix-the-runner" })
    );
    assert!(first.get("this").is_none());
    assert_eq!(v["conversations"][1]["this"], true);
    assert!(v["conversations"][1].get("workingFolder").is_none());
}

#[test]
fn filters_by_tag_and_title_then_pages() {
    let all = || {
        vec![
            conv(1, "Review the PR", &["pr-ready"], 50),
            conv(2, "Merge the pr of the runner", &["pr-ready", "bug"], 40),
            conv(3, "Write the wiki", &["docs"], 30),
            conv(4, "Another PR", &[], 20),
        ]
    };
    let v = list(all(), json!({ "tag": "PR Ready" }));
    assert_eq!(ids(&v), [id(1), id(2)].map(|i| i.to_string()));
    let v = list(all(), json!({ "query": " pr " }));
    assert_eq!(ids(&v), [id(1), id(2), id(4)].map(|i| i.to_string()));
    let v = list(all(), json!({ "query": "pr", "tag": "bug" }));
    assert_eq!(ids(&v), [id(2).to_string()]);

    let page = list(all(), json!({ "limit": 2 }));
    assert_eq!(ids(&page), [id(1), id(2)].map(|i| i.to_string()));
    assert_eq!(
        (page["total"].clone(), page["next"].clone()),
        (json!(4), json!(2))
    );
    let page = list(all(), json!({ "limit": 2, "offset": 2 }));
    assert_eq!(ids(&page), [id(3), id(4)].map(|i| i.to_string()));
    assert!(page.get("next").is_none(), "{page}");
    let past = list(all(), json!({ "offset": 9 }));
    assert!(ids(&past).is_empty());
    assert_eq!(past["total"], 4);
}

fn started_by(mut c: Conversation, parent: u8, started: bool) -> Conversation {
    c.prepared_by = Some(crate::conversation::PreparedBy {
        conversation: id(parent),
        agent: "assistant".into(),
        shared_folder: false,
        started,
    });
    c
}

#[test]
fn startedbythis_keeps_the_descendants_and_each_row_names_its_parent() {
    let all = || {
        vec![
            conv(1, "Me", &[], 50),
            started_by(conv(2, "Child", &[], 40), 1, true),
            started_by(conv(3, "Grandchild", &[], 30), 2, true),
            // Only prepared (mode `new`): not controlled, so not listed as started.
            started_by(conv(4, "Prepared", &[], 20), 1, false),
            // Started by another conversation.
            started_by(conv(5, "Other", &[], 10), 9, true),
        ]
    };
    let v = list(all(), json!({ "startedByThis": true }));
    assert_eq!(ids(&v), [id(2), id(3)].map(|i| i.to_string()));
    assert_eq!(v["conversations"][0]["startedBy"], id(1).to_string());
    assert_eq!(v["conversations"][1]["startedBy"], id(2).to_string());
    let v = list(all(), Value::Null);
    assert_eq!(v["total"], 5);
    let prepared = v["conversations"]
        .as_array()
        .and_then(|rows| rows.iter().find(|r| r["id"] == id(4).to_string()));
    assert_eq!(
        prepared.map(|r| r["preparedBy"].clone()),
        Some(json!(id(1).to_string()))
    );
}

#[test]
fn bad_params_are_refused() {
    for bad in [
        json!({ "limit": 0 }),
        json!({ "limit": LIST_MAX + 1 }),
        json!({ "offset": -1 }),
        json!({ "workspace": "other" }),
    ] {
        assert!(parse_list(&bad).is_err(), "{bad}");
    }
    assert_eq!(
        parse_list(&json!({ "tag": "  ", "query": "" })),
        Ok(ListQuery {
            limit: LIST_DEFAULT,
            ..Default::default()
        })
    );
}
