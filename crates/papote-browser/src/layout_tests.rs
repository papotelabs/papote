use super::*;

#[test]
fn the_selector_reaches_the_script_as_json() {
    let params = LayoutParams {
        selector: Some("main'); alert(1); ('".into()),
    };
    let script = run_script(&params);
    assert!(
        script.ends_with(r#"("main'); alert(1); ('", 5, 300)"#),
        "{}",
        &script[script.len() - 60..]
    );
    let whole = run_script(&LayoutParams::default());
    assert!(whole.ends_with("(null, 5, 300)"));
    assert!(whole.starts_with("((selector, maxExamples, summaryChars) => {"));
}

#[test]
fn the_script_is_one_function_opened_by_its_first_part_and_closed_by_its_last() {
    assert!(SCRIPT.starts_with("(selector, maxExamples, summaryChars) => {"));
    assert!(SCRIPT.trim_end().ends_with('}'));
}

#[test]
fn defects_come_worst_first_with_their_words_and_cut() {
    let long = "x".repeat(LAYOUT_SUMMARY_CHARS + 10);
    let examples: Vec<Value> = (0..7)
        .map(|n| {
            json!({ "target": format!("#n{n}"), "summary": long,
                    "x": 1, "y": 2, "width": 3, "height": 4 })
        })
        .collect();
    let run = json!({
        "checked": { "elements": 40, "text": 12, "interactive": 3, "images": 2, "capped": false },
        "defects": [
            { "kind": "truncated", "count": 1, "examples": [] },
            { "kind": "made-up", "count": 1, "examples": [] },
            { "kind": "none-found", "count": 0, "examples": [] },
            { "kind": "overlap", "count": 7, "examples": examples },
            { "kind": "page-overflow", "count": 1, "examples": [] },
        ],
    });
    let (defects, checked) = summarise(&run).unwrap();
    let kinds: Vec<&str> = defects.iter().map(|d| d.kind.as_str()).collect();
    assert_eq!(kinds, ["page-overflow", "overlap", "truncated", "made-up"]);
    assert_eq!(checked.elements, 40);
    assert_eq!(defects[1].count, 7);
    assert_eq!(defects[1].examples.len(), LAYOUT_EXAMPLES);
    assert_eq!(
        defects[1].examples[0].summary.chars().count(),
        LAYOUT_SUMMARY_CHARS
    );
    assert!(defects[1].help.contains("overlap"));
    assert_eq!(defects[3].help, "");
}

#[test]
fn the_address_and_title_come_from_the_same_run() {
    let run = json!({ "url": "http://localhost/a", "title": "A", "defects": [], "checked": {} });
    assert_eq!(
        place_of(&run),
        ("http://localhost/a".to_owned(), "A".to_owned())
    );
    assert_eq!(place_of(&json!({})), (String::new(), String::new()));
}

#[test]
fn an_unreadable_result_is_said() {
    let why = summarise(&json!({ "defects": "no", "checked": {} })).unwrap_err();
    assert!(why.contains("unreadable"), "{why}");
}
