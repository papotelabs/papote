use super::*;
use serde_json::json;

fn gh() -> PluginId {
    PluginId::parse("github-links").unwrap_or_else(|e| panic!("{e}"))
}

fn tags(list: &[&str]) -> Vec<String> {
    list.iter().map(|s| (*s).to_owned()).collect()
}

fn change(params: Value) -> TagChange {
    TagChange::parse(&params).unwrap_or_else(|e| panic!("{e}"))
}

#[test]
fn a_plugin_tag_is_namespaced_and_normalised_as_papote_tag_does() {
    assert_eq!(
        plugin_tag(&gh(), "  Issue  12 "),
        Ok("github-links:issue-12".to_owned())
    );
    assert!(plugin_tag(&gh(), "   ").is_err_and(|e| e.is_invalid()));
    assert!(plugin_tag(&gh(), &"x".repeat(33)).is_err_and(|e| e.is_invalid()));
    assert_eq!(
        plugin_tag(&gh(), &"x".repeat(32)),
        Ok(format!("github-links:{}", "x".repeat(32)))
    );
}

#[test]
fn a_change_reaches_only_the_plugins_own_tags() {
    let before = tags(&["bug", "github:issue-1", "github-links:issue-1"]);
    // Removing `issue-1` removes this plugin's, never `bug` nor the `github` plugin's.
    let ops = ops_of(
        &gh(),
        &change(json!({ "remove": ["issue-1", "bug", "github:issue-1"], "add": ["Issue 2"] })),
    )
    .unwrap_or_else(|e| panic!("{e}"));
    let after = changed_by(&before, &ops).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(
        after,
        tags(&["bug", "github:issue-1", "github-links:issue-2"])
    );
    // An add already there is skipped.
    let ops = ops_of(&gh(), &change(json!({ "add": ["issue-2"] }))).unwrap_or_default();
    assert_eq!(changed_by(&after, &ops), Ok(after.clone()));
}

#[test]
fn an_add_past_twelve_is_refused_whole() {
    let full: Vec<String> = (0..11).map(|i| format!("t{i}")).collect();
    let ops = ops_of(&gh(), &change(json!({ "add": ["a", "b"] }))).unwrap_or_default();
    assert_eq!(
        changed_by(&full, &ops),
        Err(TagRefusal::TooMany { now: 11 })
    );
    let words = TagRefusal::TooMany { now: 11 }.to_string();
    assert!(words.contains("at most 12 tags"), "{words}");
    // One fits; a remove in the same change makes room for the other.
    let one = ops_of(&gh(), &change(json!({ "add": ["a"] }))).unwrap_or_default();
    assert_eq!(changed_by(&full, &one).map(|t| t.len()), Ok(12));
    let mut mine = full.clone();
    mine.push("github-links:old".into());
    let swap = ops_of(&gh(), &change(json!({ "remove": ["old"], "add": ["a"] })));
    assert_eq!(
        changed_by(&mine, &swap.unwrap_or_default()).map(|t| t.len()),
        Ok(12)
    );
}

#[test]
fn ops_put_on_a_list_that_changed_keep_the_cap() {
    let mut now: Vec<String> = (0..12).map(|i| format!("t{i}")).collect();
    apply_ops(
        &mut now,
        &[
            TagOp::Remove("t0".into()),
            TagOp::Add("gh:a".into()),
            TagOp::Add("gh:b".into()),
        ],
    );
    assert_eq!(now.len(), 12);
    assert_eq!(now.last().map(String::as_str), Some("gh:a"));
}

#[test]
fn params_are_checked() {
    assert_eq!(TagChange::parse(&Value::Null), Ok(TagChange::default()));
    assert!(TagChange::parse(&json!({ "tags": [] })).is_err_and(|e| e.is_invalid()));
    assert!(TagChange::parse(&json!({ "add": "x" })).is_err_and(|e| e.is_invalid()));
    assert_eq!(
        find_param(&json!({ "tag": "issue-1" })),
        Ok("issue-1".into())
    );
    assert!(find_param(&json!({})).is_err_and(|e| e.is_invalid()));
    let words = TagRefusal::NoCaller.to_string();
    assert!(words.starts_with("no conversation is calling"), "{words}");
}
