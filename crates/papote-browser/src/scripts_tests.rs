use super::*;
use serde_json::json;

fn node(id: &str, parent: Option<&str>, role: &str, name: &str, children: &[&str]) -> Value {
    let mut n = json!({ "nodeId": id, "ignored": false, "role": { "value": role },
            "name": { "value": name }, "childIds": children });
    if let Some(parent) = parent {
        n["parentId"] = json!(parent);
    }
    n
}

#[test]
fn the_tree_is_one_named_node_a_line_wrappers_lifted() {
    let mut nodes = vec![
        node("1", None, "RootWebArea", "Demo", &["2", "8"]),
        node("2", Some("1"), "generic", "", &["3", "4", "6"]),
        node("3", Some("2"), "heading", "Hello", &["5"]),
        json!({ "nodeId": "4", "parentId": "2", "ignored": true, "role": { "value": "none" },
            "childIds": [] }),
        node("5", Some("3"), "StaticText", "Hello", &["7"]),
        node("6", Some("2"), "button", "Send \"now\"", &[]),
        node("7", Some("5"), "InlineTextBox", "Hello", &[]),
        node("8", Some("1"), "textbox", "Name", &[]),
    ];
    nodes[2]["properties"] = json!([
        { "name": "level", "value": { "type": "integer", "value": 1 } },
        { "name": "focusable", "value": { "type": "boolean", "value": true } },
    ]);
    nodes[5]["properties"] = json!([
        { "name": "focused", "value": { "type": "boolean", "value": true } },
        { "name": "disabled", "value": { "type": "boolean", "value": false } },
    ]);
    nodes[7]["value"] = json!({ "type": "string", "value": "Ada" });
    let (text, cut) = ax_outline(&nodes);
    assert!(!cut);
    assert_eq!(
        text,
        "RootWebArea \"Demo\"\n\
         \x20 heading \"Hello\" [level=1]\n\
         \x20   StaticText \"Hello\"\n\
         \x20 button \"Send \\\"now\\\"\" [focused]\n\
         \x20 textbox \"Name\" value=\"Ada\"\n"
    );
}

#[test]
fn a_long_tree_is_cut() {
    let children: Vec<String> = (0..20_000).map(|i| format!("c{i}")).collect();
    let refs: Vec<&str> = children.iter().map(String::as_str).collect();
    let mut nodes = vec![node("r", None, "list", "L", &refs)];
    nodes.extend(
        children
            .iter()
            .map(|c| node(c, Some("r"), "listitem", "an item with a name", &[])),
    );
    let (text, cut) = ax_outline(&nodes);
    assert!(cut);
    assert!(text.len() <= MAX_TEXT);
}

#[test]
fn values_reach_scripts_as_json_never_as_code() {
    let script = text_of(Some("a[title='x'] \"); alert(1); (\""));
    assert!(script.contains(r#"document.querySelector("a[title='x'] \"); alert(1); (\"")"#));
    let mut items = BTreeMap::new();
    items.insert("k</script>".to_owned(), "v\"'`".to_owned());
    let script = write_local_storage(&items, "http://localhost:1420");
    assert!(script.contains(r#"{"k</script>":"v\"'`"}"#), "{script}");
    assert!(has_text("it's").contains(r#""it's""#));
}

#[test]
fn local_storage_goes_only_to_the_top_document_of_the_opened_origin() {
    let items = BTreeMap::from([("token".to_owned(), "secret".to_owned())]);
    let script = write_local_storage(&items, "http://localhost:1420");
    assert!(
        script.contains(
            r#"if (window !== window.top || location.origin !== "http://localhost:1420") return;"#
        ),
        "{script}"
    );
    assert_eq!(
        storage_origin("http://LocalHost:1420/w/dev?x=1").as_deref(),
        Some("http://localhost:1420")
    );
    assert_eq!(
        storage_origin("https://example.com:443/").as_deref(),
        Some("https://example.com")
    );
    assert_eq!(storage_origin("about:blank"), None);
    assert_eq!(storage_origin("data:text/html,x"), None);
}

#[test]
fn text_is_cut_at_the_limit() {
    assert_eq!(cut_text("short".into()), ("short".into(), false));
    let (text, cut) = cut_text("é".repeat(MAX_TEXT + 1));
    assert!(cut);
    assert_eq!(text.chars().count(), MAX_TEXT);
}
