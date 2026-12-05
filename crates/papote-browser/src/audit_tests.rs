use super::*;
use serde_json::json;

#[test]
fn the_selector_and_tags_reach_the_script_as_json() {
    let params = AuditParams {
        selector: Some("main'); alert(1); ('".into()),
        tags: vec!["wcag2aa".into()],
    };
    let script = run_script(&params);
    assert!(
        script.contains(r#"const selector = "main'); alert(1); ('";"#),
        "{script}"
    );
    assert!(script.contains(r#""runOnly":{"type":"tag","values":["wcag2aa"]}"#));
    assert!(script.contains(r#""iframes":false"#));
    let whole = run_script(&AuditParams::default());
    assert!(whole.contains("const selector = null;"));
    assert!(!whole.contains("runOnly"));
}

#[test]
fn violations_come_worst_first_and_cut() {
    let long = "x".repeat(AUDIT_SUMMARY_CHARS + 10);
    let examples: Vec<Value> = (0..7)
        .map(|n| json!({ "target": format!("#n{n}"), "summary": long }))
        .collect();
    let run = json!({
        "version": "4.14.1",
        "violations": [
            { "id": "region", "impact": "moderate", "help": "h", "helpUrl": "u", "nodes": 1,
              "examples": [] },
            { "id": "odd", "impact": null, "help": "h", "helpUrl": "u", "nodes": 0,
              "examples": [] },
            { "id": "image-alt", "impact": "critical", "help": "Images must have alternate text",
              "helpUrl": "https://dequeuniversity.com/rules/axe/4.14/image-alt", "nodes": 7,
              "examples": examples },
        ],
        "passes": 12, "incomplete": 2, "inapplicable": 40,
    });
    let (version, violations, counts) = summarise(&run).unwrap();
    assert_eq!(version, "4.14.1");
    assert_eq!(counts, [12, 2, 40]);
    let ids: Vec<&str> = violations.iter().map(|v| v.id.as_str()).collect();
    assert_eq!(ids, ["image-alt", "region", "odd"]);
    assert_eq!(violations[0].nodes, 7);
    assert_eq!(violations[0].examples.len(), AUDIT_EXAMPLES);
    assert_eq!(
        violations[0].examples[0].summary.chars().count(),
        AUDIT_SUMMARY_CHARS
    );
}

#[test]
fn the_bundled_axe_is_the_pinned_version() {
    assert!(AXE_SOURCE.starts_with(&format!("/*! axe v{AXE_VERSION}")));
    assert!(AXE_SOURCE.contains("Mozilla Public"));
}
